//! What kind of thing belongs in the place where somebody types.
//!
//! The word at the cursor is replaced by a name that nothing has, so it doesn't matter whether the word is half of a keyword, or
//! not there yet. The tree of this text says where the name stands, and the tokens do when the code around it is too broken for a tree.

use std::sync::Arc;

use mosaic_base::{Span, Symbol};
use mosaic_check::Project;
use mosaic_syntax::Parsed;
use mosaic_syntax::ast::{
    ArgKind, Expr, ExprKind, Func, ItemKind, MemberKind, StmtKind, ThemeEntry, TypeKind,
};
use mosaic_syntax::token::{Token, TokenKind};

use super::next::Next;
use crate::question::Question;
use crate::walk::{Node, path_to};

/// A place, and what is known about it from the source alone.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place {
    /// At the top of a module.
    Item {
        /// `export` stands before it.
        is_exported: bool,
    },
    /// Directly in a declaration.
    Member(Inside),
    /// The beginning of a statement.
    Statement {
        /// The statements make views.
        in_view: bool,
    },
    /// A value.
    Value,
    /// An argument without a name so far.
    Argument,
    /// The name of an argument that has its value already.
    ArgumentName,
    /// After a dot, or a dot alone.
    Dot,
    /// A type.
    Type,
    /// A trait or service that something implements.
    Implemented,
    /// An event after `on`.
    Event,
    /// A property after `set`.
    Set {
        /// The component that a template is for.
        of: Option<Symbol>,
    },
    /// A template after `use`.
    Template {
        /// The component that it has to be for.
        of: Option<Symbol>,
        /// It is among the arguments of a view, where gestures can stand as well.
        is_argument: bool,
    },
    /// A phase after `go`.
    Phase,
    /// What an `explore` changes, after these names and a dot.
    Varied(Vec<Symbol>),
    /// A part of the path of an import, after these.
    ImportPath(Vec<Symbol>),
    /// Something that is imported from this module.
    ImportName(Vec<Symbol>),
    /// A pattern that tells cases apart.
    Pattern,
    /// The beginning of an arm of a `match`.
    Arm,
    /// The beginning of a clause of a `spec`.
    Clause,
    /// After something that goes on with one of a few words.
    Next(Next),
    /// A service or context.
    Service,
    /// A group of a theme.
    Group,
    /// A token in a group of a theme.
    Token(Symbol),
    /// One of a few names that only mean something there.
    Fixed(Fixed),
    /// Something of which there is no list, such as a name that is being invented.
    Nothing,
}

/// Names that the language has for one place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fixed {
    /// `targets { web }`
    Target,
    /// `window Main(width: 960px)`
    WindowArgument,
    /// `vary dark in …`
    Dimension,
    /// `judge contrast`
    Measure,
    /// `impl simd`
    Version,
    /// `impl web "…"`
    Platform,
    /// `verify exhaustive`
    Proof,
    /// `budget self.memory <= 1mb`
    Budget,
    /// `on .mid_android`
    Profile,
    /// `keep if self.speedup >= 1.2x`
    Speedup,
}

/// The declaration around a member.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inside {
    Component,
    Service,
    Struct,
    Enum,
    Extend,
    Trait,
    Template,
    Theme,
    App,
    Gesture,
    /// A phase of a gesture.
    Phase,
    Layout,
    Draw,
    Platform,
    Kernel,
    Explore,
}

/// The document with a name at the cursor that nothing has.
pub struct Probe {
    /// The files with this text.
    pub project: Arc<Project>,
    /// The name.
    pub name: Span,
    /// The word in the document that it stands for.
    pub word: Span,
    /// What of the word stands before the cursor.
    pub typed: String,
    /// The tokens around the name.
    pub around: Around,
}

/// What stands next to a word.
#[derive(Clone, Copy, Debug)]
pub struct Around {
    /// The token before it.
    pub before: Option<Token>,
    /// The token after it, if that is on the same line.
    pub after: Option<Token>,
    /// It is the first on its line.
    pub starts_line: bool,
}

impl Probe {
    /// `None` in comments, texts and numbers, where nothing can be offered. `known` are the files of the last one, with its name: they
    /// are taken when they are the same, and what was found out about them is right for this one, too.
    pub fn new(
        question: &Question,
        offset: u32,
        known: Option<(&Arc<Project>, Span)>,
    ) -> Option<Self> {
        let parsed = question.parsed();
        let is_inside = |span: Span| span.start < offset && offset < span.end;
        let is_comment = parsed.comments.iter().any(|comment| {
            // A comment to the end of the line goes on when something is added to it, also after spaces.
            let sources = question.project.sources();
            let after = question
                .text()
                .get(comment.span.end as usize..offset as usize);
            is_inside(comment.span)
                || !sources.slice(comment.span).ends_with("*/")
                    && after.is_some_and(|after| !after.contains('\n'))
        });
        if is_comment {
            return None;
        }
        let word = word_at(question, offset)?;
        let typed = question.text()[word.start as usize..offset as usize].to_owned();
        // The first letter says a lot to the parser.
        let marker = match question.text()[word.start as usize..].starts_with(char::is_uppercase)
            && !word.is_empty()
        {
            true => "Mosaic_here",
            false => "mosaic_here",
        };
        let old = question.text();
        let mut text = String::with_capacity(old.len() + marker.len());
        text.push_str(&old[..word.start as usize]);
        text.push_str(marker);
        text.push_str(&old[word.end as usize..]);
        let name = Span::new(word.file, word.start, word.start + marker.len() as u32);
        let file = question.file();
        let known = known.filter(|(project, of)| {
            *of == name
                && *project.sources().file(file).text == *text
                && project.is_same_but_for(file, &question.project)
        });
        let project = known.map(|(project, _)| project.clone());
        let project = project.unwrap_or_else(|| {
            let mut project = (*question.project).clone();
            project.set_file(file, text);
            Arc::new(project)
        });
        let around = around(project.parsed(question.file()), name);
        Some(Self {
            project,
            name,
            word,
            typed,
            around,
        })
    }

    /// Whether the name is one after a `$` in a text, where nothing longer than a name can stand.
    pub fn is_in_text(&self) -> bool {
        let before = self.around.before;
        before.is_some_and(|token| {
            token.kind == TokenKind::StrName && token.span.end == self.name.end
        })
    }

    pub(super) fn parsed(&self) -> &Parsed {
        self.project.parsed(self.name.file)
    }

    /// Where the name stands.
    pub fn place(&self) -> Place {
        if let Some(fixed) = self.measured() {
            return Place::Fixed(fixed);
        }
        if let Some(next) = self.next() {
            return Place::Next(next);
        }
        match self.around.before.map(|token| token.kind) {
            Some(TokenKind::Impl) => {
                return Place::Fixed(match self.item_around() {
                    Some(ItemKind::Platform(_)) => Fixed::Platform,
                    _ => Fixed::Version,
                });
            }
            Some(TokenKind::Verify) => return Place::Fixed(Fixed::Proof),
            _ => {}
        }
        let path = path_to(&self.parsed().module, self.name);
        let place = path.and_then(|path| self.in_tree(&path));
        place.unwrap_or_else(|| self.in_tokens())
    }

    /// What only a `budget` and `keep if` ask about.
    fn measured(&self) -> Option<Fixed> {
        let tokens = &self.parsed().tokens;
        let at = tokens.partition_point(|token| token.span.start < self.name.start);
        // From the start of the statement.
        let first = tokens[..at].iter().rposition(|token| {
            token.newline_before || matches!(token.kind, TokenKind::LBrace | TokenKind::Semi)
        });
        let kinds = tokens[first.unwrap_or(0)..at]
            .iter()
            .map(|token| token.kind);
        let kinds = kinds.skip_while(|kind| matches!(kind, TokenKind::LBrace | TokenKind::Semi));
        let kinds: Vec<TokenKind> = kinds.collect();
        Some(match kinds.as_slice() {
            [TokenKind::Budget] => Fixed::Budget,
            [TokenKind::Budget, .., TokenKind::On] => Fixed::Profile,
            [TokenKind::Budget, .., TokenKind::On, TokenKind::Dot] => Fixed::Profile,
            [TokenKind::Keep, TokenKind::If] => Fixed::Speedup,
            [
                TokenKind::Keep,
                TokenKind::If,
                TokenKind::SelfWord,
                TokenKind::Dot,
            ] => Fixed::Speedup,
            _ => return None,
        })
    }

    /// What gets the value that the name is a part of. `state a = a` can't mean itself.
    pub fn owner(&self) -> Option<Symbol> {
        let path = path_to(&self.parsed().module, self.name)?;
        path.iter().rev().find_map(|node| {
            let (name, value) = match node {
                Node::Const(it) => (it.name, &it.value),
                Node::Param(it) => (it.name, it.default.as_ref()?),
                _ => return None,
            };
            let is_in_value =
                value.span.start <= self.name.start && self.name.end <= value.span.end;
            is_in_value.then_some(name.name)
        })
    }

    /// The item around the name.
    pub fn item_around(&self) -> Option<&ItemKind> {
        let mut items = self.parsed().module.items.iter();
        let around =
            items.find(|item| item.span.start <= self.name.start && self.name.end <= item.span.end);
        around.map(|item| &item.kind)
    }

    /// Whether the name is in a test.
    pub fn is_in_test(&self) -> bool {
        matches!(self.item_around(), Some(ItemKind::Test(_)))
    }

    fn in_tree(&self, path: &[Node]) -> Option<Place> {
        let (name, above) = path.split_last()?;
        let parent = above.last()?;
        Some(match (name, parent) {
            (Node::Pattern(_), _) => {
                let mut around = above.iter().rev();
                let is_test = around.find_map(|node| match node {
                    Node::Arm(_) => Some(true),
                    Node::Expr(e) => Some(matches!(e.kind, ExprKind::Is(..))),
                    Node::Stmt(_) => Some(false),
                    _ => None,
                });
                match is_test {
                    Some(true) => Place::Pattern,
                    _ => Place::Nothing,
                }
            }
            (Node::Expr(_), _) => match explored(path) {
                Some(found) => Place::Fixed(found),
                None => self.value(path),
            },
            (Node::Ident(_), Node::Expr(e)) => match &e.kind {
                ExprKind::Member { object, .. } => match varied(above, object) {
                    Some(before) => Place::Varied(before),
                    None => Place::Dot,
                },
                ExprKind::Implied(_) => Place::Dot,
                // `render A() with { clock }`
                ExprKind::Render(_) => Place::Service,
                _ => Place::Nothing,
            },
            (Node::Ident(_), Node::Pattern(_)) => Place::Dot,
            (Node::Ident(_), Node::Arg(_)) => match is_of_window(above) {
                true => Place::Fixed(Fixed::WindowArgument),
                false => Place::ArgumentName,
            },
            (Node::Ident(ident), Node::Handler(handler)) if handler.event.span == ident.span => {
                Place::Event
            }
            (Node::Ident(_), Node::Style(_)) => Place::Set {
                of: target(above).or_else(|| callee(above)),
            },
            (Node::Ident(_), Node::Path(_)) => self.in_path(above)?,
            (Node::Ident(ident), Node::Item(item)) => match &item.kind {
                ItemKind::Import(import) => {
                    let names: Vec<Symbol> = import.path.iter().map(|part| part.name).collect();
                    match import.path.iter().position(|part| part.span == ident.span) {
                        Some(at) => Place::ImportPath(names[..at].to_vec()),
                        None => {
                            let names_of = import.names.iter().flatten();
                            let mut names_of = names_of.map(|name| name.name.span);
                            match names_of.any(|span| span == ident.span) {
                                true => Place::ImportName(names),
                                false => Place::Nothing,
                            }
                        }
                    }
                }
                // `struct A { count }`: a field without its type can be anything. Behind another one it needs a line of its own, or a comma.
                ItemKind::Struct(it)
                    if it.name.span != ident.span
                        && (self.starts_statement()
                            || self.around.before.map(|t| t.kind) == Some(TokenKind::Comma)) =>
                {
                    Place::Member(Inside::Struct)
                }
                // Without `case` before it, this is going to be that word.
                ItemKind::Enum(it)
                    if it.name.span != ident.span
                        && self.around.before.map(|t| t.kind) != Some(TokenKind::Case) =>
                {
                    Place::Member(Inside::Enum)
                }
                ItemKind::App(it) if it.targets.iter().any(|target| target.span == ident.span) => {
                    Place::Fixed(Fixed::Target)
                }
                _ => Place::Nothing,
            },
            (Node::Ident(_), Node::Member(member)) => match &member.kind {
                MemberKind::Consume(_) | MemberKind::Mount { .. } | MemberKind::Watch { .. } => {
                    Place::Service
                }
                _ => Place::Nothing,
            },
            (Node::Ident(_), Node::Stmt(stmt)) if matches!(stmt.kind, StmtKind::Go(_)) => {
                Place::Phase
            }
            (Node::Ident(ident), Node::Func(func)) => match is_need(func, ident.span) {
                true => Place::Service,
                false => Place::Nothing,
            },
            (Node::Ident(_), Node::ThemeEntry(entry)) => match entry {
                ThemeEntry::Token(_) => match above.iter().nth_back(1) {
                    Some(Node::ThemeEntry(ThemeEntry::Group(group, _))) => Place::Token(group.name),
                    _ => Place::Member(Inside::Theme),
                },
                _ => Place::Group,
            },
            (Node::Ident(_), Node::Setting(..)) => match above.first() {
                Some(Node::Item(item)) if matches!(item.kind, ItemKind::App(_)) => {
                    Place::Member(Inside::App)
                }
                _ => Place::Nothing,
            },
            _ => Place::Nothing,
        })
    }

    /// The place of something that the parser took for an expression.
    fn value(&self, path: &[Node]) -> Place {
        // `name(…)` stands where the name does.
        let mut path = path;
        while let [above @ .., Node::Expr(call), Node::Expr(callee)] = path
            && let ExprKind::Call(it) = &call.kind
            && it.callee.span == callee.span
        {
            path = &path[..above.len() + 1];
        }
        let above = &path[..path.len() - 1];
        match above.last() {
            Some(Node::Arg(arg)) => match &arg.kind {
                ArgKind::Value { name: None, .. } if is_of_window(above) => {
                    Place::Fixed(Fixed::WindowArgument)
                }
                ArgKind::Value { name: None, .. } => Place::Argument,
                _ => Place::Value,
            },
            Some(Node::Stmt(stmt)) => {
                if !matches!(stmt.kind, StmtKind::Expr(_)) || !self.starts_statement() {
                    return Place::Value;
                }
                match above.iter().nth_back(1) {
                    Some(Node::Member(_)) => Place::Member(self.item(above)),
                    _ => Place::Statement {
                        in_view: is_view(above),
                    },
                }
            }
            _ => Place::Value,
        }
    }

    /// Whether nothing of the statement stands before the name. In `on click => na` it does.
    fn starts_statement(&self) -> bool {
        let before = self.around.before.map(|token| token.kind);
        self.around.starts_line
            || matches!(
                before,
                None | Some(
                    TokenKind::LBrace
                        | TokenKind::RBrace
                        | TokenKind::Semi
                        | TokenKind::FatArrow
                        | TokenKind::Private
                )
            )
    }

    fn item(&self, path: &[Node]) -> Inside {
        match path.first() {
            Some(Node::Item(item)) => match &item.kind {
                ItemKind::Service(_) => Inside::Service,
                ItemKind::Gesture(_) => Inside::Gesture,
                ItemKind::Platform(_) => Inside::Platform,
                _ => Inside::Component,
            },
            _ => Inside::Component,
        }
    }

    fn in_path(&self, above: &[Node]) -> Option<Place> {
        let is_first = above.last().is_some_and(|node| match node {
            Node::Path(path) => path.parts.first().is_some_and(|p| p.span == self.name),
            _ => false,
        });
        Some(match above.iter().nth_back(1)? {
            Node::Use(_) => Place::Template {
                of: target(above).or_else(|| callee(above)),
                is_argument: matches!(above.iter().nth_back(2), Some(Node::Arg(_))),
            },
            _ if !is_first => Place::Dot,
            Node::Type(ty) => match above.iter().nth_back(2) {
                Some(Node::Item(item)) => match &item.kind {
                    ItemKind::Extend(extend)
                        if extend
                            .implements
                            .as_ref()
                            .is_some_and(|i| i.span == ty.span) =>
                    {
                        Place::Implemented
                    }
                    _ => Place::Type,
                },
                _ => Place::Type,
            },
            Node::Item(item) => match &item.kind {
                ItemKind::Service(_) => Place::Implemented,
                _ => Place::Value,
            },
            Node::Stmt(_) => Place::Service,
            _ => Place::Dot,
        })
    }

    /// The same from the tokens alone.
    fn in_tokens(&self) -> Place {
        let tokens = &self.parsed().tokens;
        let at = tokens.partition_point(|token| token.span.start < self.name.start);
        let before = &tokens[..at];
        let last = before.last().map(|token| token.kind);
        let text = |token: &Token| Symbol::new(self.project.sources().slice(token.span));
        match last {
            Some(TokenKind::On) => return Place::Event,
            Some(TokenKind::Vary | TokenKind::Across) => return Place::Fixed(Fixed::Dimension),
            Some(TokenKind::Judge) => return Place::Fixed(Fixed::Measure),
            Some(TokenKind::Go) => return Place::Phase,
            Some(TokenKind::Use) => {
                // A template begins a line with it, a view has it in its arguments.
                let of = before.iter().rev().nth(1).map(|token| token.kind);
                return Place::Template {
                    of: None,
                    is_argument: matches!(of, Some(TokenKind::LParen | TokenKind::Comma)),
                };
            }
            Some(TokenKind::Set) => return Place::Set { of: None },
            Some(TokenKind::Consume | TokenKind::Needs) => return Place::Service,
            Some(TokenKind::Import) => return Place::ImportPath(Vec::new()),
            Some(TokenKind::Dot | TokenKind::QuestionDot) => {
                // `import a.` at the end of a file.
                let line: Vec<&Token> = before.iter().rev().take(16).collect();
                let import = line.iter().position(|t| t.kind == TokenKind::Import);
                let is_path = |t: &&&Token| t.kind.is_word() || t.kind == TokenKind::Dot;
                return match import {
                    Some(at) if line[..at].iter().all(|t| is_path(&t)) => {
                        let names = line[..at].iter().rev();
                        let names = names.filter(|t| t.kind.is_word());
                        Place::ImportPath(names.map(|t| text(t)).collect())
                    }
                    _ => Place::Dot,
                };
            }
            _ => {}
        }
        // What opened the braces around the name says what is in them.
        let mut depth = 0;
        let mut open = None;
        for (i, token) in before.iter().enumerate().rev() {
            match token.kind {
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => depth += 1,
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket if depth > 0 => {
                    depth -= 1;
                }
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => {
                    open = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let Some(open) = open else {
            return match (self.around.starts_line, last) {
                (_, Some(TokenKind::Export)) => Place::Item { is_exported: true },
                (_, None) | (true, _) => Place::Item { is_exported: false },
                _ => Place::Nothing,
            };
        };
        if tokens[open].kind != TokenKind::LBrace {
            return Place::Nothing;
        }
        if last == Some(TokenKind::Comma) && !self.around.starts_line {
            return self.after_comma(&tokens[..open]);
        }
        if !self.starts_statement() {
            return Place::Nothing;
        }
        // `component A<T> {`: the word that the line begins with, or one after `export`.
        let mut start = open;
        while start > 0 && !tokens[start].newline_before {
            start -= 1;
        }
        let words = tokens[start..open].iter();
        let mut words = words
            .skip_while(|token| matches!(token.kind, TokenKind::Export | TokenKind::Intrinsic));
        let inside = match words.next().map(|token| token.kind) {
            Some(TokenKind::Component) => Inside::Component,
            Some(TokenKind::Platform) => Inside::Platform,
            Some(TokenKind::Service) => Inside::Service,
            Some(TokenKind::Struct) => Inside::Struct,
            Some(TokenKind::Enum) => Inside::Enum,
            Some(TokenKind::Extend) => Inside::Extend,
            Some(TokenKind::Trait) => Inside::Trait,
            Some(TokenKind::Template) => Inside::Template,
            Some(TokenKind::Theme) => Inside::Theme,
            Some(TokenKind::App) => Inside::App,
            Some(TokenKind::Gesture) => Inside::Gesture,
            Some(TokenKind::Layout) => Inside::Layout,
            Some(TokenKind::Draw) => Inside::Draw,
            Some(TokenKind::Kernel) => Inside::Kernel,
            Some(TokenKind::Explore) => Inside::Explore,
            Some(TokenKind::Spec) => return Place::Clause,
            Some(TokenKind::Import) => {
                let words = tokens[start..open]
                    .iter()
                    .filter(|t| t.kind.is_word())
                    .skip(1);
                return Place::ImportName(words.map(text).collect());
            }
            Some(TokenKind::Ident) if self.is_in_theme(&tokens[..start]) => {
                return Place::Token(text(&tokens[start]));
            }
            _ if tokens[start..open]
                .iter()
                .any(|t| t.kind == TokenKind::When) =>
            {
                match self.item_around() {
                    Some(ItemKind::Gesture(_)) => Inside::Phase,
                    _ => Inside::Template,
                }
            }
            _ if tokens[start..open]
                .iter()
                .any(|t| t.kind == TokenKind::Match) =>
            {
                return Place::Arm;
            }
            _ => return Place::Statement { in_view: false },
        };
        Place::Member(inside)
    }

    /// The place after a comma in braces, with the tokens before these.
    fn after_comma(&self, before: &[Token]) -> Place {
        if let [above @ .., name] = before
            && name.kind.is_name()
            && self.is_in_theme(above)
        {
            return Place::Token(Symbol::new(self.project.sources().slice(name.span)));
        }
        let mut depth = 0;
        for token in before.iter().rev() {
            match token.kind {
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => depth += 1,
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket if depth > 0 => {
                    depth -= 1;
                }
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => break,
                TokenKind::Semi | TokenKind::Comma if depth == 0 => break,
                TokenKind::Match if depth == 0 => return Place::Arm,
                TokenKind::Enum if depth == 0 => return Place::Member(Inside::Enum),
                TokenKind::Struct if depth == 0 => return Place::Member(Inside::Struct),
                _ => {}
            }
            if token.newline_before {
                break;
            }
        }
        Place::Nothing
    }

    /// Whether the innermost braces that are open belong to a theme.
    fn is_in_theme(&self, before: &[Token]) -> bool {
        let mut depth = 0;
        for (i, token) in before.iter().enumerate().rev() {
            match token.kind {
                TokenKind::RBrace => depth += 1,
                TokenKind::LBrace if depth > 0 => depth -= 1,
                TokenKind::LBrace => {
                    let line = before[..i].iter().rev();
                    let mut line = line.take(6);
                    return line.any(|token| token.kind == TokenKind::Theme);
                }
                _ => {}
            }
        }
        false
    }
}

fn is_need(func: &Func, name: Span) -> bool {
    func.needs.iter().any(|need| need.span == name)
}

/// The component that the template around a place is for.
fn target(path: &[Node]) -> Option<Symbol> {
    path.iter().find_map(|node| match node {
        Node::Item(item) => match &item.kind {
            ItemKind::Template(template) => match &template.target.kind {
                TypeKind::Named(path, _) => path.parts.last().map(|name| name.name),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

/// Whether an argument at the end of a path is one of a window.
fn is_of_window(path: &[Node]) -> bool {
    matches!(path, [.., Node::Item(item), Node::Arg(_)] if matches!(item.kind, ItemKind::App(_)))
}

/// What a value directly in an `explore` stands for.
fn explored(path: &[Node]) -> Option<Fixed> {
    let [Node::Item(item), rest @ ..] = path else {
        return None;
    };
    let ItemKind::Explore(explore) = &item.kind else {
        return None;
    };
    let [Node::Expr(e), ..] = rest else {
        return None;
    };
    let mut dimensions = explore.vary.iter().chain(&explore.across);
    if explore
        .judge
        .as_ref()
        .is_some_and(|judge| judge.span == e.span)
    {
        return Some(Fixed::Measure);
    }
    // Also the start of `self.width`.
    let (_, around) = rest.split_last()?;
    let is_start = around.iter().all(|node| match node {
        Node::Expr(e) => matches!(e.kind, ExprKind::Member { .. }),
        _ => false,
    });
    (is_start && dimensions.any(|(what, _)| what.span == e.span)).then_some(Fixed::Dimension)
}

/// What stands before the dot, if an `explore` changes what comes after it: `theme.color` or `self`.
fn varied(above: &[Node], object: &Expr) -> Option<Vec<Symbol>> {
    let [Node::Item(item), Node::Expr(what), ..] = above else {
        return None;
    };
    let ItemKind::Explore(explore) = &item.kind else {
        return None;
    };
    let mut dimensions = explore.vary.iter().chain(&explore.across);
    if !dimensions.any(|(e, _)| e.span == what.span) {
        return None;
    }
    let mut names = Vec::new();
    let mut e = object;
    loop {
        match &e.kind {
            ExprKind::Member { object, name, .. } => {
                names.push(name.name);
                e = object;
            }
            ExprKind::Name(name) => {
                names.push(*name);
                break;
            }
            ExprKind::SelfValue => {
                names.push(Symbol::new("self"));
                break;
            }
            _ => return None,
        }
    }
    names.reverse();
    Some(names)
}

/// The component that is used around a place.
fn callee(path: &[Node]) -> Option<Symbol> {
    path.iter().rev().find_map(|node| match node {
        Node::Expr(e) => match &e.kind {
            ExprKind::Call(call) => match &call.callee.kind {
                ExprKind::Name(name) => Some(*name),
                ExprKind::Member { name, .. } => Some(name.name),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

/// Whether statements in a place make views.
fn is_view(path: &[Node]) -> bool {
    for (i, node) in path.iter().enumerate().rev() {
        match node {
            Node::Handler(_) | Node::Const(_) | Node::Setting(..) | Node::Param(_) => return false,
            Node::Member(member) => return matches!(member.kind, MemberKind::View(_)),
            Node::Func(func) => {
                let ret = func.ret.as_ref().map(|ty| &ty.kind);
                return matches!(ret, Some(TypeKind::Named(path, _))
                    if path.parts.last().is_some_and(|name| name.name == "View"));
            }
            // Windows of apps have views directly.
            Node::Item(item) => return matches!(item.kind, ItemKind::App(_)),
            Node::Expr(e) => match &e.kind {
                // Braces after a call are children, and an argument can be anything.
                ExprKind::Call(_) => {
                    return matches!(path.get(i + 1), Some(Node::Block(_)));
                }
                ExprKind::Views(_) => return true,
                ExprKind::If(_) | ExprKind::Match(_) | ExprKind::Block(_) => {}
                _ => return false,
            },
            _ => {}
        }
    }
    false
}

fn around(parsed: &Parsed, name: Span) -> Around {
    let tokens = &parsed.tokens;
    let at = tokens.partition_point(|token| token.span.start < name.start);
    let own = tokens.get(at);
    let after = tokens.get(at + 1);
    Around {
        before: at.checked_sub(1).map(|i| tokens[i]),
        after: after
            .filter(|token| !token.newline_before && token.kind != TokenKind::Eof)
            .copied(),
        starts_line: own.is_none_or(|own| own.newline_before) || at == 0,
    }
}

/// The word that a position is in, or an empty place.
fn word_at(question: &Question, offset: u32) -> Option<Span> {
    let empty = Span::new(question.file(), offset, offset);
    let text = question.text();
    let mut found = empty;
    // Where a number ends to which a dot was just added: a decimal is more likely than a member.
    let mut number = None;
    let mut last: Option<Token> = None;
    for token in &question.parsed().tokens {
        let span = token.span;
        let before = last.replace(*token);
        if span.start > offset {
            break;
        }
        match token.kind {
            TokenKind::Number => number = Some(span.end),
            TokenKind::Dot if number == Some(span.start) && span.end == offset => return None,
            _ => {}
        }
        if !span.touches(offset) {
            continue;
        }
        let is_inside = span.start < offset && offset < span.end;
        match token.kind {
            TokenKind::StrName if span.start < offset => {
                found = Span::new(span.file, span.start + 1, span.end);
            }
            // The text goes on after `$name`, and one without a quote ends after `${name`.
            TokenKind::StrText | TokenKind::StrEnd
                if span.start == offset
                    && before.is_some_and(|before| match before.kind {
                        TokenKind::StrName => true,
                        TokenKind::StrClose => before.span.is_empty(),
                        _ => false,
                    }) => {}
            TokenKind::Str | TokenKind::StrStart | TokenKind::StrText | TokenKind::StrEnd
                if is_inside
                    || (token.broken && span.end == offset)
                    || token.kind == TokenKind::StrText =>
            {
                // A `$` that nothing follows yet is text.
                let before = &text[..offset as usize];
                let is_raw = text[span.start as usize..].starts_with('#');
                if is_raw || !before.ends_with('$') || before.ends_with("\\$") {
                    return None;
                }
            }
            TokenKind::Number | TokenKind::Color | TokenKind::Char if span.start < offset => {
                return None;
            }
            TokenKind::Error if span.start < offset => return None,
            kind if kind.is_word() || kind == TokenKind::Underscore => found = span,
            _ => {}
        }
    }
    Some(found)
}
