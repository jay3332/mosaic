//! Which themes are in force at which place, and what a token is there.
//!
//! Themes lie on each other like sheets of paper, and all that lie at a place are its *pile* ([`PileId`]). The checker, the
//! prover, the interpreter and the backends ask [`Stacks`] instead of [`Program::themes`], so that there is one answer.
//!
//! ```
//! # use mosaic_base::{IndexVec, Span};
//! use mosaic_ir::{builder::*, stacks::{Stacks, Window}, *};
//!
//! # let mut b = Builder::new();
//! # b.program.tokens.push(Token { name: "space.md".into(), ty: TypeTable::PX, derived: None });
//! # for (name, size) in [("Base", 12.0), ("Compact", 8.0)] {
//! #     b.program.themes.push(Theme {
//! #         name: name.into(),
//! #         values: IndexVec::from_iter([px(size)]),
//! #         spans: IndexVec::from_iter([Span::default()]),
//! #         span: Span::default(),
//! #     });
//! # }
//! # let program = b.finish(); // with the themes `Base` and `Compact`
//! # let (compact, space) = (ThemeId(1), TokenId(0));
//! let stacks = Stacks::of(&program);
//! let window = stacks.window(Window::default());
//! let part = stacks.on(window, compact, None);
//! let value = stacks.value(&program, part, space).unwrap();
//! assert_eq!(print::expr(&program, None, &Default::default(), value), "8.0px");
//! ```
//!
//! # Rules
//!
//! - A pile is one whole theme. [`Stacks::on`] forgets what is around it, because a theme has a value for every token.
//! - The form of a theme that a program makes while it runs, with `theme.dark` or `theme.light`, is this theme with another
//!   `look.dark`, and with everything that is made from that.
//! - A layer has the pile of the place where it is written.

mod places;

use mosaic_base::{Span, Symbol, define_index};

use crate::opt::evaluate::{Evaluator, TokenValues};
use crate::{Const, Expr, ExprKind, Program, ThemeId, TokenId, TypeTable};

pub use places::Places;
pub(crate) use places::named;

define_index! {
    /// All themes that are in force at a place, as one.
    PileId;
}

/// What a window is like, as far as that decides which theme it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Window {
    /// It is a terminal.
    pub is_terminal: bool,
    /// Dark colors are preferred.
    pub is_dark: bool,
}

impl Window {
    /// All that there are, the light one that isn't a terminal first.
    pub const ALL: [Self; 4] = [
        Self::new(false, false),
        Self::new(false, true),
        Self::new(true, false),
        Self::new(true, true),
    ];

    /// A window like this.
    pub const fn new(is_terminal: bool, is_dark: bool) -> Self {
        Self {
            is_terminal,
            is_dark,
        }
    }
}

/// The piles of a program. They stay right as long as nobody adds themes or tokens to it.
#[derive(Clone, Debug)]
pub struct Stacks {
    windows: [PileId; 4],
    /// The token `look.dark`.
    dark: Option<TokenId>,
    /// `false` and `true`, for the forms of a theme.
    said: [Expr; 2],
}

/// The forms of a theme: as it is, light, and dark.
const FORMS: u32 = 3;

impl Stacks {
    /// Finds the piles of a program.
    pub fn of(program: &Program) -> Self {
        let mut tokens = program.tokens.iter_enumerated();
        let dark = tokens
            .find(|(_, token)| token.name == "look.dark")
            .map(|(id, _)| id);
        let said = [false, true].map(|is_dark| {
            let kind = ExprKind::Const(Const::Bool(is_dark));
            Expr::new(kind, TypeTable::BOOL, Span::default())
        });
        Self {
            windows: Window::ALL.map(|window| of_window(program, window, dark)),
            dark,
            said,
        }
    }

    /// The pile of a window: the themes of the app. Without an app, these are `Base` and `BaseDark`, and `TerminalTheme` and its
    /// dark form in a terminal.
    pub fn window(&self, window: Window) -> PileId {
        self.windows[usize::from(window.is_terminal) * 2 + usize::from(window.is_dark)]
    }

    /// The pile with this theme on top. `is_dark` is for the forms that a running program makes; a form that the theme says itself has
    /// a number of its own.
    pub fn on(&self, pile: PileId, theme: ThemeId, is_dark: Option<bool>) -> PileId {
        // A whole theme covers everything that lies below it.
        let _ = pile;
        whole(theme, is_dark)
    }

    /// The pile of a layer that is written at a place with this one.
    pub fn layer(&self, pile: PileId) -> PileId {
        pile
    }

    /// The theme on top of a pile.
    pub fn top(&self, pile: PileId) -> ThemeId {
        ThemeId(pile.0 / FORMS)
    }

    /// Whether the pile is the dark or the light form of [`Self::top`] that a running program made.
    pub fn form(&self, pile: PileId) -> Option<bool> {
        match pile.0 % FORMS {
            0 => None,
            form => Some(form == 2),
        }
    }

    /// The token that says whether a pile is dark.
    pub fn dark(&self) -> Option<TokenId> {
        self.dark
    }

    /// What a token is in a pile, made from other tokens of the same pile. `None` if nobody gives it a value, which the checker has reported.
    pub fn value<'a>(
        &'a self,
        program: &'a Program,
        pile: PileId,
        token: TokenId,
    ) -> Option<&'a Expr> {
        let written = || program.themes.get(self.top(pile))?.values.get(token);
        let derived = || program.tokens[token].derived.as_ref();
        match self.form(pile) {
            Some(is_dark) if self.dark == Some(token) => Some(&self.said[usize::from(is_dark)]),
            // What has been worked out for the theme can be wrong for its other form.
            Some(_) => derived().or_else(written),
            None => written().or_else(derived),
        }
    }

    /// The values of all tokens in a pile.
    pub fn table(
        &self,
        program: &Program,
        evaluator: &mut Evaluator<'_>,
        pile: PileId,
    ) -> TokenValues {
        evaluator.tokens(|token| self.value(program, pile, token))
    }

    /// The name of a pile, for people.
    pub fn name(&self, program: &Program, pile: PileId) -> String {
        let theme = program.themes.get(self.top(pile));
        let name = theme.map_or("Base", |theme| theme.name.as_str());
        match self.form(pile) {
            None => name.to_string(),
            Some(false) => format!("{name}.light"),
            Some(true) => format!("{name}.dark"),
        }
    }
}

fn whole(theme: ThemeId, is_dark: Option<bool>) -> PileId {
    let form = is_dark.map_or(0, |is_dark| 1 + u32::from(is_dark));
    PileId(theme.0 * FORMS + form)
}

fn of_window(program: &Program, window: Window, look: Option<TokenId>) -> PileId {
    let named = |name: &str| {
        let mut themes = program.themes.iter_enumerated();
        themes
            .find(|(_, theme)| theme.name == name)
            .map(|(id, _)| id)
    };
    let (light, dark) = match (&program.app, window.is_terminal) {
        (Some(app), false) => (app.theme, Some(app.dark_theme)),
        (Some(app), true) => (app.terminal_theme, Some(app.terminal_dark_theme)),
        (None, is_terminal) => {
            let terminal = is_terminal.then(|| named("TerminalTheme")).flatten();
            let light = terminal.or_else(|| named("Base")).unwrap_or(ThemeId(0));
            let name = |id| {
                program
                    .themes
                    .get(id)
                    .map(|theme: &crate::Theme| theme.name)
            };
            let name = name(light).unwrap_or(Symbol::new("Base"));
            (light, named(&format!("{name}Dark")))
        }
    };
    let is_dark = || {
        let value = program.themes.get(light)?.values.get(look?)?;
        Some(matches!(value.kind, ExprKind::Const(Const::Bool(true))))
    };
    match dark {
        _ if !window.is_dark => whole(light, None),
        Some(dark) if dark != light => whole(dark, None),
        // One for both, and it is dark already.
        _ if is_dark() == Some(true) => whole(light, None),
        // One for both is the same theme with `look.dark = true`.
        _ => whole(light, Some(true)),
    }
}
