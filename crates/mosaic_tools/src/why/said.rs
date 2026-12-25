//! What is written about a property at a call: its arguments, the templates that it uses, and those that the theme uses for it.
//!
//! The program itself has only what can count: the checker leaves out what something stronger hides in any case. Who asks why a template
//! does nothing wants to see that, too, so this reads the source.

use mosaic_base::{Span, Symbol};
use mosaic_syntax::ast::{
    Arg, ArgKind, ArgMode, Call, Expr, ExprKind, ItemKind, Style, StyleKind, Template, Theme,
    ThemeEntry, TypeKind, Use,
};
use mosaic_syntax::parse_expr;

use super::names;
use crate::workspace::Workspace;

/// One value for a property, where it is written.
#[derive(Clone, Debug)]
pub(super) struct Written {
    /// The value.
    pub value: Span,
    /// Has `raw` in front.
    pub raw: bool,
    /// The conditions around it, the outermost first.
    pub when: Vec<Span>,
    /// The template that says it, if it isn't an argument.
    pub template: Option<Used>,
}

/// A template at a place where it is used.
#[derive(Clone, Debug)]
pub(super) struct Used {
    pub name: Symbol,
    /// The declaration.
    pub declared: Span,
    /// `use Danger(tint: …)`, where its arguments are.
    pub at: Span,
    /// The theme that uses it for all views of its kind.
    pub theme: Option<Symbol>,
}

/// What a call can say something about.
#[derive(Clone, Copy)]
pub(super) struct Called<'a> {
    /// The whole call.
    pub span: Span,
    /// What is called.
    pub name: &'a str,
    /// The property that an argument without a name is for.
    pub first: Option<Symbol>,
    /// The theme in force.
    pub theme: Option<&'a str>,
}

/// Collects what is written, the strongest first.
struct Reader<'a> {
    workspace: &'a Workspace,
    wanted: &'a dyn Fn(&str) -> bool,
    /// Where the text that is read begins. The places in its tree count from there.
    from: u32,
    when: Vec<Span>,
    template: Option<Used>,
    found: Vec<Written>,
}

/// Everything that is said at a call about the names that are `wanted`, the strongest first.
pub(super) fn at_call(
    workspace: &Workspace,
    called: Called,
    wanted: &dyn Fn(&str) -> bool,
) -> Vec<Written> {
    let mut reader = Reader {
        workspace,
        wanted,
        from: called.span.start,
        when: Vec::new(),
        template: None,
        found: Vec::new(),
    };
    if let Some(call) = call_at(workspace, called.span) {
        reader.arguments(call.args.as_deref().unwrap_or(&[]), called.first);
    }
    reader.from = 0;
    if let Some(theme) = called.theme {
        reader.theme(theme, called.name);
    }
    reader.found
}

/// The call that is written at a place. Its own places count from there.
pub(super) fn call_at(workspace: &Workspace, span: Span) -> Option<Call> {
    let text = workspace.sources().slice(span);
    match parse_expr(span.file, text).0.kind {
        ExprKind::Call(call) => Some(*call),
        _ => None,
    }
}

/// The name of the property that an argument at a place is about: the place counts from the call.
pub(super) fn property_at(call: &Call, at: u32, first: Option<Symbol>) -> Option<Symbol> {
    fn in_styles(styles: &[Style], at: u32) -> Option<Symbol> {
        let style = styles.iter().find(|style| style.span.touches(at))?;
        match &style.kind {
            StyleKind::Set { name, .. } => Some(name.name),
            StyleKind::When { rules, .. } => in_styles(rules, at),
            StyleKind::Use(_) => None,
        }
    }
    let arg = call
        .args
        .iter()
        .flatten()
        .find(|arg| arg.span.touches(at))?;
    match &arg.kind {
        ArgKind::Value { name, .. } => name.map(|name| name.name).or(first),
        ArgKind::When(_, rules) => in_styles(rules, at),
        ArgKind::On(_) | ArgKind::Use(_) => None,
    }
}

impl Reader<'_> {
    fn at(&self, span: Span) -> Span {
        Span::new(span.file, span.start + self.from, span.end + self.from)
    }

    fn add(&mut self, value: &Expr, raw: bool) {
        self.found.push(Written {
            value: self.at(value.span),
            raw,
            when: self.when.clone(),
            template: self.template.clone(),
        });
    }

    fn arguments(&mut self, args: &[Arg], first: Option<Symbol>) {
        for arg in args.iter().rev() {
            if let ArgKind::When(cond, styles) = &arg.kind {
                self.under(cond, styles);
            }
        }
        let mut values = Vec::new();
        for (at, arg) in args.iter().enumerate() {
            if let ArgKind::Value { name, mode, value } = &arg.kind
                && let Some(name) = name.map(|name| name.name).or(first.filter(|_| at == 0))
            {
                values.push((name, value, *mode == ArgMode::Raw));
            }
        }
        self.values(values);
        for arg in args.iter().rev() {
            if let ArgKind::Use(used) = &arg.kind {
                self.template(used, None);
            }
        }
    }

    /// Values in one list: of two that are about the same, the more exact one wins, and then the later one.
    fn values(&mut self, mut values: Vec<(Symbol, &Expr, bool)>) {
        values.retain(|(name, ..)| (self.wanted)(name.as_str()));
        values.reverse();
        values.sort_by_key(|(name, ..)| std::cmp::Reverse(names::rank(name.as_str())));
        for (_, value, raw) in values {
            self.add(value, raw);
        }
    }

    fn under(&mut self, cond: &Expr, styles: &[Style]) {
        self.when.push(self.at(cond.span));
        self.styles(styles);
        self.when.pop();
    }

    fn styles(&mut self, styles: &[Style]) {
        for style in styles.iter().rev() {
            if let StyleKind::When { cond, rules } = &style.kind {
                self.under(cond, rules);
            }
        }
        let sets = styles.iter().filter_map(|style| match &style.kind {
            StyleKind::Set { name, raw, value } => Some((name.name, value, *raw)),
            _ => None,
        });
        self.values(sets.collect());
        for style in styles.iter().rev() {
            if let StyleKind::Use(used) = &style.kind {
                self.template(used, None);
            }
        }
    }

    fn template(&mut self, used: &Use, theme: Option<Symbol>) {
        let Some(name) = used.name.parts.last() else {
            return;
        };
        let place = self.at(name.span);
        let workspace = self.workspace;
        let Some((declared, template)) = declared(workspace, place) else {
            return;
        };
        let end = used
            .args
            .iter()
            .flatten()
            .last()
            .map_or(place, |arg| self.at(arg.span));
        // What a template says by using another one is still what the first one says at the call.
        let outer = self.template.clone();
        let theme = theme.or(outer.as_ref().and_then(|used| used.theme));
        self.template = Some(Used {
            name: name.name,
            declared,
            at: outer.as_ref().map_or(place.to(end), |used| used.at),
            theme,
        });
        let from = std::mem::take(&mut self.from);
        self.styles(&template.rules);
        self.from = from;
        self.template = outer;
    }

    /// What a theme uses for a component. Of a theme and those that it extends, the nearest one counts that uses something.
    fn theme(&mut self, name: &str, component: &str) {
        let mut next = Some(Symbol::new(name));
        // A theme that extends itself is an error, but the text can still be there.
        for _ in 0..32 {
            let Some(theme) = next.and_then(|name| theme_called(self.workspace, name)) else {
                return;
            };
            let uses = theme.entries.iter().filter_map(|entry| match entry {
                ThemeEntry::Use(used, on) => match &on.kind {
                    TypeKind::Named(path, _) => Some((used, path.parts.last()?.name)),
                    _ => None,
                },
                _ => None,
            });
            if let Some((used, _)) = uses.into_iter().find(|(_, on)| on.as_str() == component) {
                self.template(used, Some(theme.name.name));
                return;
            }
            next = theme
                .base
                .as_ref()
                .and_then(|base| Some(base.parts.last()?.name));
        }
    }
}

/// The template that a name refers to, with the place of the whole declaration.
fn declared(workspace: &Workspace, name: Span) -> Option<(Span, &Template)> {
    let index = &workspace.checked().index;
    let key = |span: Span| (span.file, span.start);
    let from = index
        .references
        .partition_point(|(span, _)| key(*span) < key(name));
    let (_, definition) = index.references[from..]
        .iter()
        .find(|(span, _)| *span == name)?;
    let place = index.definitions[*definition].span;
    let items = &workspace.project().parsed(place.file).module.items;
    items.iter().find_map(|item| match &item.kind {
        ItemKind::Template(template) if template.name.span == place => Some((item.span, template)),
        _ => None,
    })
}

fn theme_called(workspace: &Workspace, name: Symbol) -> Option<&Theme> {
    let project = workspace.project();
    let items = project
        .files()
        .flat_map(|file| &project.parsed(file).module.items);
    items.into_iter().find_map(|item| match &item.kind {
        ItemKind::Theme(theme) if theme.name.name == name => Some(theme),
        _ => None,
    })
}
