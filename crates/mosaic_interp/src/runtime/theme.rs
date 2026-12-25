//! Themes: the values of tokens, and which theme is in force where.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use mosaic_abi::PropId;
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::{ThemeId, TokenId};
use mosaic_scene::{StyleDef, StyleValue};

use super::Runtime;
use super::convert::{kind_of, lasting, motion};
use crate::instance::{Due, Flags, Level, Scope, ThemeAt};
use crate::plan::{Dep, Part};
use crate::value::Theme;
use crate::views::{Item, Place, Root};
use crate::{Code, Trap, Value};

/// The theme for the code that runs.
#[derive(Clone, Default)]
pub(crate) enum InForce {
    /// That of the place where the block is shown to which the code belongs.
    #[default]
    Own,
    /// That of the window.
    Window,
    /// That of a part of the tree.
    Part(Rc<ThemeAt>),
}

impl InForce {
    /// The theme for what is shown on a level.
    pub(super) fn on(level: &Level) -> Self {
        level.theme_here().map_or(Self::Window, Self::Part)
    }
}

/// The values of a theme, as far as somebody asked for them.
pub(super) struct Table {
    theme: Theme,
    values: IndexVec<TokenId, OnceCell<Value>>,
    /// Tokens that are being evaluated.
    running: RefCell<Vec<TokenId>>,
    /// As the scene has them.
    tokens: OnceCell<Vec<mosaic_scene::Value>>,
    /// Its number in each window that uses it for a part.
    scenes: RefCell<Vec<(u32, mosaic_scene::ThemeId)>>,
}

/// The tokens with the outermost values of a window.
#[derive(Clone, Copy)]
pub(super) struct Outermost {
    color: Option<TokenId>,
    font: Option<TokenId>,
    focus_ring: Option<TokenId>,
    surface: Option<TokenId>,
}

impl Outermost {
    pub(super) fn new(token: impl Fn(&str) -> Option<TokenId>) -> Self {
        Self {
            color: token("color.text"),
            font: token("font.body"),
            focus_ring: token("color.focus"),
            surface: token("color.surface"),
        }
    }

    /// The style for the root of a window.
    pub(super) fn style(&self) -> StyleDef {
        let values = [
            (PropId::Color, self.color),
            (PropId::Font, self.font),
            (PropId::FocusRing, self.focus_ring),
        ];
        let base = values
            .into_iter()
            .filter_map(|(prop, token)| Some((prop, StyleValue::Token(token?.index() as u32))))
            .collect();
        StyleDef {
            base,
            rules: Vec::new(),
        }
    }
}

impl Runtime {
    /// Code in the views of a block, at this place, uses the theme in force there. Gives what was in force before.
    pub(super) fn enter_theme(&mut self, scope: &Rc<Scope>, place: &Place) -> InForce {
        let own = &scope.instance().level;
        let here = if Rc::ptr_eq(own, &place.level) {
            InForce::Own
        } else {
            InForce::on(&place.level)
        };
        std::mem::replace(&mut self.theme_now, here)
    }

    /// The theme of the window: the light or the dark one.
    fn window_theme(&self, window: u32) -> Theme {
        let around = self.around(window);
        if let Some(theme) = around.theme {
            return theme;
        }
        let named = |name: &str| {
            let mut themes = self.program.themes.iter_enumerated();
            themes
                .find(|(_, theme)| theme.name.as_str() == name)
                .map(|(id, _)| id)
        };
        let (light, dark) = match (&self.program.app, self.is_terminal) {
            (Some(app), true) => (app.terminal_theme, app.terminal_dark_theme),
            (Some(app), false) => (app.theme, app.dark_theme),
            (None, is_terminal) => {
                let terminal = is_terminal.then(|| named("TerminalTheme")).flatten();
                let theme = terminal.or_else(|| named("Base")).unwrap_or(ThemeId(0));
                (theme, theme)
            }
        };
        match around.dark {
            false => Theme {
                id: light,
                dark: None,
            },
            // One for both.
            true if dark == light => Theme {
                id: light,
                dark: Some(true),
            },
            true => Theme {
                id: dark,
                dark: None,
            },
        }
    }

    /// The theme for code of a block, or of the program itself.
    fn theme_for(&self, scope: Option<&Rc<Scope>>) -> Theme {
        if let Some(theme) = self.computing {
            return theme;
        }
        let part = match (&self.theme_now, scope) {
            (InForce::Part(part), _) => part.theme.get(),
            (InForce::Window, _) | (InForce::Own, None) => None,
            (InForce::Own, Some(scope)) => {
                scope.level.theme_here().and_then(|part| part.theme.get())
            }
        };
        part.unwrap_or_else(|| self.window_theme(scope.map_or(0, |scope| scope.inst().window)))
    }

    /// The value of a token for code of a block.
    pub(crate) fn token_at(
        &mut self,
        scope: Option<&Rc<Scope>>,
        token: TokenId,
    ) -> Result<Value, Trap> {
        if let Some((_, value)) = self.given_tokens.iter().find(|(id, _)| *id == token) {
            return Ok(value.clone());
        }
        let table = self.table(self.theme_for(scope));
        self.token_in(&table, token)
    }

    /// Whether the theme for code of a block is a dark one.
    pub(super) fn is_dark(&mut self, scope: Option<&Rc<Scope>>) -> Result<bool, Trap> {
        let table = self.table(self.theme_for(scope));
        self.is_dark_table(&table)
    }

    fn is_dark_table(&mut self, table: &Rc<Table>) -> Result<bool, Trap> {
        match self.dark_token {
            Some(token) => Ok(self.token_in(table, token)?.as_bool()),
            None => Ok(table.theme.dark.unwrap_or(false)),
        }
    }

    fn table(&mut self, theme: Theme) -> Rc<Table> {
        if let Some(table) = self.themes.iter().find(|table| table.theme == theme) {
            return table.clone();
        }
        let table = Rc::new(Table {
            theme,
            values: self
                .program
                .tokens
                .iter()
                .map(|_| OnceCell::new())
                .collect(),
            running: RefCell::default(),
            tokens: OnceCell::new(),
            scenes: RefCell::default(),
        });
        self.themes.push(table.clone());
        table
    }

    fn token_in(&mut self, table: &Rc<Table>, token: TokenId) -> Result<Value, Trap> {
        if let Some(value) = table.values[token].get() {
            return Ok(value.clone());
        }
        if let (Some(dark), true) = (table.theme.dark, self.dark_token == Some(token)) {
            return Ok(Value::Bool(dark));
        }
        if let Some((_, value)) = self.usual.tokens.iter().find(|(id, _)| *id == token) {
            return Ok(table.values[token].get_or_init(|| value.clone()).clone());
        }
        if table.running.borrow().contains(&token) {
            let message = format!(
                "the token `{}` needs itself",
                self.program.tokens[token].name
            );
            return Err(Trap::new(Code::TooDeep, message));
        }
        let program = self.program.clone();
        let values = program
            .themes
            .get(table.theme.id)
            .map(|theme| &theme.values);
        let expr = program.tokens[token]
            .derived
            .as_ref()
            .or_else(|| values?.get(token));
        let Some(expr) = expr else {
            let message = format!(
                "the theme has no value for `{}`",
                program.tokens[token].name
            );
            return Err(Trap::new(Code::Unsupported, message));
        };
        table.running.borrow_mut().push(token);
        let around = self.computing.replace(table.theme);
        let value = self.run_expr(None, &IndexVec::new(), expr);
        self.computing = around;
        table.running.borrow_mut().pop();
        let value = value?;
        Ok(table.values[token].get_or_init(|| value).clone())
    }

    /// The values of all tokens for a scene. Those that can't be evaluated are unset: a style that uses one stops the program when it is made.
    fn scene_tokens(&mut self, table: &Rc<Table>) -> Vec<mosaic_scene::Value> {
        if let Some(tokens) = table.tokens.get() {
            return tokens.clone();
        }
        let program = self.program.clone();
        let tokens = program.tokens.iter_enumerated().map(|(id, token)| {
            let (Some(kind), Ok(value)) = (kind_of(&program, token.ty), self.token_in(table, id))
            else {
                return mosaic_scene::Value::Unset;
            };
            lasting(&value, kind, &mut self.images)
        });
        let tokens: Vec<_> = tokens.collect();
        table.tokens.get_or_init(|| tokens).clone()
    }

    /// Makes sure that a style can be used: all of its tokens have a value.
    pub(super) fn check_tokens(&mut self, window: u32, tokens: &[TokenId]) -> Result<(), Trap> {
        let table = self.table(self.window_theme(window));
        tokens
            .iter()
            .try_for_each(|token| self.token_in(&table, *token).map(drop))
    }

    /// Gives a window the theme that is right for its surroundings.
    pub(super) fn show_theme(&mut self, window: u32) -> Result<(), Trap> {
        let table = self.table(self.window_theme(window));
        let tokens = self.scene_tokens(&table);
        let dark = self.is_dark_table(&table)?;
        let settle = (self.settle_token)
            .and_then(|token| self.token_in(&table, token).ok())
            .map(|value| motion(&value));
        let surface = match self.outermost.surface.map(|token| &tokens[token.index()]) {
            Some(mosaic_scene::Value::Color(color)) => Some(*color),
            _ => None,
        };
        let scene = self.scene_of(window);
        scene.set_theme(tokens, dark);
        if let Some(surface) = surface {
            scene.set_backdrop(surface);
        }
        if let Some(settle) = settle {
            scene.set_settle_motion(settle);
        }
        self.themes_changed = self.now.next();
        Ok(())
    }

    /// When any theme changed last, which is at least as late as that of the code of a block.
    pub(super) fn theme_changed(&self, _: &Scope) -> u64 {
        self.themes_changed
    }

    /// The level for something with the property `theme`, if it has one.
    pub(super) fn themed_level(
        &mut self,
        theme: Option<&Part>,
        scope: Option<&Rc<Scope>>,
        root: Option<&Rc<Root>>,
        around: &Rc<Level>,
    ) -> Result<Option<Rc<Level>>, Trap> {
        let Some(part) = theme else { return Ok(None) };
        let value = self.run_part(part, scope, root)?;
        let theme = Rc::new(ThemeAt {
            theme: Cell::new(as_theme(&value)),
        });
        Ok(Some(Level::new(
            Some(around.clone()),
            Vec::new(),
            Some(theme),
        )))
    }

    /// Tells the scene which theme a node uses.
    pub(super) fn use_theme(&mut self, window: u32, node: mosaic_scene::NodeId, level: &Level) {
        let Some(at) = &level.theme else { return };
        let id = at.theme.get().map(|theme| self.scene_theme(window, theme));
        self.scene_of(window).use_theme(node, id);
    }

    fn scene_theme(&mut self, window: u32, theme: Theme) -> mosaic_scene::ThemeId {
        let table = self.table(theme);
        if let Some((_, id)) = table.scenes.borrow().iter().find(|(w, _)| *w == window) {
            return *id;
        }
        let tokens = self.scene_tokens(&table);
        let dark = self.is_dark_table(&table).unwrap_or(false);
        let id = self.scene_of(window).define_theme(tokens, dark);
        table.scenes.borrow_mut().push((window, id));
        id
    }

    /// Changes the theme for a part of the tree, and notes the code there that depends on it.
    pub(super) fn change_theme(
        &mut self,
        level: &Level,
        value: &Value,
        items: &[Item],
        scope: Option<&Rc<Scope>>,
    ) {
        let Some(at) = &level.theme else { return };
        if at.theme.replace(as_theme(value)) == as_theme(value) {
            return;
        }
        self.themes_changed = self.now.next();
        if let Some(scope) = scope {
            expect_theme(scope);
        }
        items.iter().for_each(theme_moved);
    }

    /// The usual motion of a transition that comes or goes.
    pub(super) fn usual_motion(
        &mut self,
        scope: Option<&Rc<Scope>>,
        leaves: bool,
    ) -> Result<Option<mosaic_scene::Motion>, Trap> {
        let token = if leaves {
            self.exit_token
        } else {
            self.enter_token
        };
        token
            .map(|token| self.token_at(scope, token).map(|value| motion(&value)))
            .transpose()
    }
}

/// A value of the type `Theme` or `Theme?`.
fn as_theme(value: &Value) -> Option<Theme> {
    match value {
        Value::Theme(theme) => Some(*theme),
        _ => None,
    }
}

/// Everything in an item can have another theme now.
fn theme_moved(item: &Item) {
    // This finds the scopes in nodes too.
    item.scopes(&mut scope_moved);
}

/// Notes the code of a block and of everything in it that depends on the theme.
pub(super) fn scope_moved(scope: &Rc<Scope>) {
    if scope.inst.is_some() {
        super::changes::mark(scope, &scope.plan.theme_readers);
        super::changes::touch(scope);
    } else {
        expect_theme(scope);
    }
    for item in &*scope.contents.borrow() {
        item.scopes(&mut scope_moved);
    }
}

pub(super) fn expect_theme(scope: &Rc<Scope>) {
    let Some(block) = scope.plan.blocks.get(scope.block) else {
        return;
    };
    let mut due = false;
    for (ran, reaction) in scope.ran.iter().zip(&block.reactions) {
        if reaction.deps.contains(&Dep::Theme) && ran.due.get() == Due::No {
            ran.due.set(Due::Maybe);
            due = true;
        }
    }
    if due {
        scope.flag(Flags::DUE);
    }
}

/// The number of a token with this name.
pub(super) fn token_named(program: &mosaic_ir::Program, name: &str) -> Option<TokenId> {
    program
        .tokens
        .iter_enumerated()
        .find(|(_, token)| token.name.as_str() == name)
        .map(|(id, _)| id)
}
