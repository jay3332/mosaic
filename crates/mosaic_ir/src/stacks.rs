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
//! - `theme: T` puts `T` on top. The themes that `T` extends come with it, down to the first one that is there already. If `T` itself is there
//!   already, it moves to the top. The value of a token comes from the highest theme that says it, and what it is made from is looked for in the whole
//!   pile.
//! - The checker knows all piles that there can be. Each is a theme of its own in [`Program::themes`], with a value for every token, and
//!   [`Program::laid`] says which one a theme makes of what is around it. Where that has nothing to say, it is the theme alone: it says all that is
//!   around, or extends it.
//! - The form of a theme that a program makes while it runs, with `theme.dark` or `theme.light`, is this theme with another
//!   `look.dark`, and with everything that is made from that.
//! - A pile also has a size of text, a step of [`TEXT_SIZES`]: that of its window. Fonts and controls are larger in it, and with them what is made from them.
//!   [`MORE_CONTRAST`] is added to the step where the person has asked the system for more contrast. There, `look.high_contrast` is true in every theme.
//! - A layer has the pile of the place where it is written.

mod places;

use mosaic_abi::{MORE_CONTRAST, PropId, TEXT_SIZES, follows_text, font_sized, sized};
use std::collections::HashMap;
use std::sync::Arc;

use mosaic_base::{Idx, Span, define_index};

use crate::opt::evaluate::{Evaluator, TokenValues};
use crate::{
    Attr, BlockId, CompId, Const, Expr, ExprKind, Program, ThemeId, TokenId, Ty, TypeTable, View,
};

pub use places::{Lay, Places, named};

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
    /// The token `look.high_contrast`.
    contrast: Option<TokenId>,
    /// `false` and `true`, for the forms of a theme.
    said: [Expr; 2],
    /// How many themes the program has. One without any has the forms of one.
    themes: u32,
    /// Where the optimizer has put them for more contrast, or 0.
    more: u32,
    /// [`Program::laid`], by the pile around and the theme.
    laid: Arc<HashMap<(PileId, PileId), PileId>>,
}

/// The forms of a theme: as it is, light, and dark.
const FORMS: u32 = 3;

impl Stacks {
    /// Finds the piles of a program.
    pub fn of(program: &Program) -> Self {
        let called = |name: &str| {
            let mut tokens = program.tokens.iter_enumerated();
            tokens
                .find(|(_, token)| token.name == name)
                .map(|(id, _)| id)
        };
        let dark = called("look.dark");
        let more = program.contrast_themes().unwrap_or(0);
        let themes = if more > 0 {
            more
        } else {
            program.themes.len() as u32
        };
        let laid = program.laid.iter().map(|laid| {
            let [around, theme] = [laid.around, laid.theme].map(|(theme, form)| whole(theme, form));
            ((around, theme), whole(laid.gives, None))
        });
        let laid = laid.collect();
        let said = [false, true].map(|is_dark| {
            let kind = ExprKind::Const(Const::Bool(is_dark));
            Expr::new(kind, TypeTable::BOOL, Span::default())
        });
        Self {
            windows: Window::ALL.map(|window| of_window(program, window, dark)),
            dark,
            contrast: called("look.high_contrast"),
            said,
            themes: themes.max(1),
            more,
            laid: Arc::new(laid),
        }
    }

    /// The pile of a window: the themes of the app. Without an app, these are the [usual ones](Program::usual).
    pub fn window(&self, window: Window) -> PileId {
        self.windows[usize::from(window.is_terminal) * 2 + usize::from(window.is_dark)]
    }

    /// The pile with this theme on top. `is_dark` is for the forms that a running program makes; a form that the theme says itself has
    /// a number of its own.
    pub fn on(&self, pile: PileId, theme: ThemeId, is_dark: Option<bool>) -> PileId {
        let theme = whole(theme, is_dark);
        // The size of text stays.
        let gives = self.laid.get(&(self.sized(pile, 0), theme));
        self.sized(gives.copied().unwrap_or(theme), self.step(pile))
    }

    /// The pile of a window that somebody gives a theme from outside, such as a test: this theme and nothing else.
    pub fn alone(&self, theme: ThemeId, is_dark: Option<bool>) -> PileId {
        whole(theme, is_dark)
    }

    /// The same pile with this size of text, a step of [`TEXT_SIZES`], and more contrast if [`MORE_CONTRAST`] is added to it. Only a program whose app
    /// follows the size of text has other sizes than 0.
    pub fn sized(&self, pile: PileId, step: u8) -> PileId {
        let whole = self.themes * FORMS;
        PileId(pile.0 % whole + u32::from(step) * whole)
    }

    /// The size of text of a pile, and whether it has more contrast, as [`Self::sized`] takes them.
    pub fn step(&self, pile: PileId) -> u8 {
        (pile.0 / (self.themes * FORMS)) as u8
    }

    /// The pile of a layer that is written at a place with this one.
    pub fn layer(&self, pile: PileId) -> PileId {
        pile
    }

    /// The theme on top of a pile.
    pub fn top(&self, pile: PileId) -> ThemeId {
        ThemeId(pile.0 / FORMS % self.themes)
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

    /// What a token is in a pile, made from other tokens of the same pile. For a token that [follows the size of text](follows_text) this is the usual
    /// value, which [`make_larger`] is for. `None` if nobody gives it a value, which the checker has reported.
    pub fn value<'a>(
        &'a self,
        program: &'a Program,
        pile: PileId,
        token: TokenId,
    ) -> Option<&'a Expr> {
        let written = || program.themes.get(self.top(pile))?.values.get(token);
        let derived = || program.tokens[token].derived.as_ref();
        if self.step(pile) >= MORE_CONTRAST {
            if self.contrast == Some(token) {
                return Some(&self.said[1]);
            }
            let is_form = self.form(pile).is_some();
            if self.more > 0 && !(is_form && self.dark == Some(token)) {
                let theme = ThemeId(self.top(pile).0 + self.more);
                let made = || program.themes.get(theme)?.values.get(token);
                return match is_form {
                    true => derived().or_else(made),
                    false => made().or_else(derived),
                };
            }
        }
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
        let step = self.step(pile);
        let usual = evaluator.tokens(|token| self.value(program, pile, token));
        if step.is_multiple_of(MORE_CONTRAST) {
            return usual;
        }
        // From the usual values: a size that is made from another one is larger once, and not twice.
        let larger = program.tokens.iter_enumerated().map(|(id, token)| {
            let mut value = follows_text(token.name.as_str())
                .then(|| evaluator.written(&usual, id, Span::default()))??;
            make_larger(program, &mut value, step);
            Some(value)
        });
        let larger: Vec<Option<Expr>> = larger.collect();
        evaluator.tokens(|token| {
            let follows = follows_text(program.tokens[token].name.as_str());
            match &larger[token.index()] {
                Some(value) => Some(value),
                None if follows => None,
                None => self.value(program, pile, token),
            }
        })
    }

    /// The name of a pile, for people.
    pub fn name(&self, program: &Program, pile: PileId) -> String {
        let theme = program.themes.get(self.top(pile));
        let name = theme.map_or("none", |theme| theme.name.as_str());
        let name = match self.form(pile) {
            None => name.to_string(),
            Some(false) => format!("{name}.light"),
            Some(true) => format!("{name}.dark"),
        };
        let step = self.step(pile);
        let name = match TEXT_SIZES.get(usize::from(step % MORE_CONTRAST)) {
            Some(size) if !step.is_multiple_of(MORE_CONTRAST) => format!("{name}, text {size}x"),
            _ => name,
        };
        match step >= MORE_CONTRAST {
            true => format!("{name}, more contrast"),
            false => name,
        }
    }
}

/// Whether the root of a component can have a theme of its own, so that one that a use gives it lies below that.
pub fn has_theme_at_root(program: &Program, comp: CompId) -> bool {
    has_theme_in(program, comp, &mut vec![comp])
}

/// `seen` are the components whose roots have been looked at, which can show each other.
fn has_theme_in(program: &Program, comp: CompId, seen: &mut Vec<CompId>) -> bool {
    let of = &program.comps[comp];
    let is_given = |attrs: &[Attr]| attrs.iter().any(|attr| attr.prop == PropId::Theme);
    let mut is_in = |view: &View| match view {
        View::Node(node) => is_given(&node.attrs),
        View::Comp(usage) => {
            let is_new = !seen.contains(&usage.comp);
            seen.push(usage.comp);
            is_given(&usage.outer) || is_new && has_theme_in(program, usage.comp, seen)
        }
        _ => false,
    };
    let mut block = BlockId(0);
    loop {
        match of.blocks[block].views.as_slice() {
            [view @ (View::Node(_) | View::Comp(_))] => return is_in(view),
            [View::ProvideContext { body, .. } | View::ProvideService { body, .. }] => {
                block = *body;
            }
            [] => return false,
            _ => {
                let mut views = of.blocks.iter().flat_map(|block| &block.views);
                return !program.laid.is_empty() || views.any(is_in);
            }
        }
    }
}

/// Makes the value of a token larger, a length or the size and the lines of a font, if it is a constant. Everything else in it stays.
pub fn make_larger(program: &Program, value: &mut Expr, step: u8) {
    match &mut value.kind {
        ExprKind::Const(Const::Float(length)) => *length = sized(*length, step),
        ExprKind::Convert(_, of) | ExprKind::Some(of) => make_larger(program, of, step),
        ExprKind::Struct(parts) => {
            let Ty::Struct(id, _) = program.types.get(value.ty) else {
                return;
            };
            let fields = &program.structs[*id].fields;
            let size = fields.iter().position(|field| field.name == "size");
            let Some(size) = size.and_then(|at| length_in(&mut parts[at]).copied()) else {
                return;
            };
            for (field, part) in fields.iter().zip(parts) {
                if matches!(field.name.as_str(), "size" | "line")
                    && let Some(length) = length_in(part)
                {
                    *length = font_sized(*length, size, step);
                }
            }
        }
        _ => {}
    }
}

/// The length that an expression is, if it is a constant.
fn length_in(value: &mut Expr) -> Option<&mut f64> {
    match &mut value.kind {
        ExprKind::Const(Const::Float(length)) => Some(length),
        ExprKind::Convert(_, of) | ExprKind::Some(of) => length_in(of),
        _ => None,
    }
}

fn whole(theme: ThemeId, is_dark: Option<bool>) -> PileId {
    let form = is_dark.map_or(0, |is_dark| 1 + u32::from(is_dark));
    PileId(theme.0 * FORMS + form)
}

fn of_window(program: &Program, window: Window, look: Option<TokenId>) -> PileId {
    let (light, dark) = match (&program.app, window.is_terminal) {
        (Some(app), false) => (app.theme, app.dark_theme),
        (Some(app), true) => (app.terminal_theme, app.terminal_dark_theme),
        (None, false) => (program.usual.light, program.usual.dark),
        (None, true) => (program.usual.terminal, program.usual.terminal_dark),
    };
    let is_dark = || {
        let value = program.themes.get(light)?.values.get(look?)?;
        Some(matches!(value.kind, ExprKind::Const(Const::Bool(true))))
    };
    match () {
        () if !window.is_dark => whole(light, None),
        () if dark != light => whole(dark, None),
        // One for both, and it is dark already.
        () if is_dark() == Some(true) => whole(light, None),
        // One for both is the same theme with `look.dark = true`.
        () => whole(light, Some(true)),
    }
}
