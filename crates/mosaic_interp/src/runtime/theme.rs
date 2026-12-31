//! Themes: the values of tokens, and which theme is in force where.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use mosaic_abi::{MORE_CONTRAST, PropId, follows_text, font_sized, sized};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::stacks::{PileId, Window};
use mosaic_ir::{CompId, Program, TokenId, Ty, TyId};
use mosaic_scene::{StyleDef, StyleValue};

use super::Runtime;
use super::convert::{kind_of, lasting, motion};
use crate::instance::{Due, Flags, Level, Scope, ThemeAt};
use crate::plan::{Dep, Part};
use crate::value::Theme;
use crate::views::{Item, Place, Root, add_scopes_in};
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

/// The values in a pile of themes, as far as somebody asked for them.
pub(super) struct Table {
    pile: PileId,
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

    /// The pile of a window: the light or the dark one.
    fn window_pile(&self, window: u32) -> PileId {
        let around = self.around(window);
        let pile = (self.stacks).window(Window::new(self.is_terminal, around.dark));
        let pile = match around.theme {
            Some(theme) => self.stacks.alone(theme.id, theme.dark),
            None => pile,
        };
        self.stacks.sized(pile, self.step())
    }

    /// The size of text in all windows, a step of [`mosaic_abi::TEXT_SIZES`], with [`MORE_CONTRAST`] if the person wants that. In a terminal there is one.
    fn step(&self) -> u8 {
        if self.is_terminal {
            return 0;
        }
        let app = self.program.app.as_ref();
        let follows = app.is_some_and(|app| app.follows_text_size);
        let size = if follows { self.look.text_size } else { 0 };
        size + if self.look.high_contrast {
            MORE_CONTRAST
        } else {
            0
        }
    }

    /// Gives the themes of the parts of a window the values that they have with the size of text and the contrast that it has now.
    pub(super) fn show_parts(&mut self, window: u32) -> Result<(), Trap> {
        for table in self.themes.clone() {
            let pile = self.stacks.sized(table.pile, self.step());
            let mut scenes = table.scenes.borrow_mut();
            let Some(at) = scenes.iter().position(|(w, _)| *w == window) else {
                continue;
            };
            if pile == table.pile {
                continue;
            }
            let (_, id) = scenes.swap_remove(at);
            drop(scenes);
            let sized = self.table(pile);
            let tokens = self.scene_tokens(&sized);
            let dark = self.is_dark_table(&sized)?;
            self.scene_of(window).change_theme(id, tokens, dark);
            sized.scenes.borrow_mut().push((window, id));
        }
        Ok(())
    }

    /// The pile inside of something with the property `theme`.
    fn pile_at(&self, at: &ThemeAt, window: u32) -> PileId {
        let around = match &at.around {
            Some(around) => self.pile_at(around, window),
            None => self.window_pile(window),
        };
        match at.theme.get() {
            Some(theme) => self.stacks.on(around, theme.id, theme.dark),
            None => around,
        }
    }

    /// What a window shows, from the outside to the inside: each component, and the pile around it.
    pub(crate) fn piles_of(&self, window: u32) -> Vec<(CompId, PileId)> {
        let top = self.windows.get(window as usize);
        let mut found = Vec::new();
        let mut open: Vec<_> = top.and_then(|w| w.top.clone()).into_iter().collect();
        while let Some(scope) = open.pop() {
            if scope.inst.is_some() {
                let part = scope.level.theme_here();
                let pile = part.map(|part| self.pile_at(&part, window));
                let pile = pile.unwrap_or_else(|| self.window_pile(window));
                found.push((scope.plan.comp, pile));
            }
            let before = open.len();
            add_scopes_in(&scope, &mut open);
            open[before..].reverse();
        }
        found
    }

    /// The pile for code of a block, or of the program itself.
    fn pile_for(&self, scope: Option<&Rc<Scope>>) -> PileId {
        if let Some(pile) = self.computing {
            return pile;
        }
        let window = scope.map_or(0, |scope| scope.inst().window);
        let part = match (&self.theme_now, scope) {
            (InForce::Part(part), _) => Some(part.clone()),
            (InForce::Window, _) | (InForce::Own, None) => None,
            (InForce::Own, Some(scope)) => scope.level.theme_here(),
        };
        match part {
            Some(part) => self.pile_at(&part, window),
            None => self.window_pile(window),
        }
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
        let table = self.table(self.pile_for(scope));
        self.token_in(&table, token)
    }

    /// Whether the theme for code of a block is a dark one.
    pub(super) fn is_dark(&mut self, scope: Option<&Rc<Scope>>) -> Result<bool, Trap> {
        let table = self.table(self.pile_for(scope));
        self.is_dark_table(&table)
    }

    fn is_dark_table(&mut self, table: &Rc<Table>) -> Result<bool, Trap> {
        match self.stacks.dark() {
            Some(token) => Ok(self.token_in(table, token)?.as_bool()),
            None => Ok(self.stacks.form(table.pile).unwrap_or(false)),
        }
    }

    fn table(&mut self, pile: PileId) -> Rc<Table> {
        if let Some(table) = self.themes.iter().find(|table| table.pile == pile) {
            return table.clone();
        }
        let table = Rc::new(Table {
            pile,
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
        let stacks = self.stacks.clone();
        if let (Some(dark), true) = (stacks.form(table.pile), stacks.dark() == Some(token)) {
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
        let step = stacks.step(table.pile);
        let size = step % MORE_CONTRAST;
        if size > 0 && follows_text(program.tokens[token].name.as_str()) {
            // From the usual value: one that is made from another one is larger once, and not twice.
            let usual = self.table(stacks.sized(table.pile, step - size));
            let mut value = self.token_in(&usual, token)?;
            make_larger(&program, program.tokens[token].ty, &mut value, size);
            return Ok(table.values[token].get_or_init(|| value).clone());
        }
        // The optimizer has worked out what is made of tokens, but not with those that somebody has given values since, or that are larger.
        let derived = program.tokens[token].derived.as_ref();
        let derived = derived.filter(|_| step > 0 || !self.usual.tokens.is_empty());
        let Some(expr) = derived.or_else(|| stacks.value(&program, table.pile, token)) else {
            let message = format!(
                "the theme has no value for `{}`",
                program.tokens[token].name
            );
            return Err(Trap::new(Code::Unsupported, message));
        };
        table.running.borrow_mut().push(token);
        let around = self.computing.replace(table.pile);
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
        let table = self.table(self.window_pile(window));
        tokens
            .iter()
            .try_for_each(|token| self.token_in(&table, *token).map(drop))
    }

    /// Gives a window the theme that is right for its surroundings.
    pub(super) fn show_theme(&mut self, window: u32) -> Result<(), Trap> {
        let table = self.table(self.window_pile(window));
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

    /// Gives tokens other values in all themes while the program runs.
    pub(crate) fn set_tokens(&mut self, tokens: Vec<(TokenId, Value)>) {
        self.usual.tokens = tokens;
        let before = std::mem::take(&mut self.themes);
        self.turn("a change in the settings of the system", |rt| {
            for table in before {
                let scenes = table.scenes.take();
                if scenes.is_empty() {
                    continue;
                }
                let next = rt.table(table.pile);
                let tokens = rt.scene_tokens(&next);
                let dark = rt.is_dark_table(&next)?;
                for (window, id) in &scenes {
                    rt.scene_of(*window).change_theme(*id, tokens.clone(), dark);
                }
                next.scenes.borrow_mut().extend(scenes);
            }
            for window in 0..rt.windows.len() as u32 {
                rt.show_theme(window)?;
                rt.theme_has_moved(window);
                rt.environment_is_new(window);
            }
            Ok(())
        });
    }

    /// Notes the code of a window that depends on the theme, and that of all services.
    pub(super) fn theme_has_moved(&self, window: u32) {
        let top = self.windows[window as usize].top.clone();
        self.services.iter().chain(&top).for_each(scope_moved);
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
            around: around.theme_here(),
        });
        Ok(Some(Level::new(
            Some(around.clone()),
            Vec::new(),
            Some(theme),
        )))
    }

    /// Tells the scene which theme a node uses. What that makes of the one around it, the scene has from [`Self::show_laid`].
    pub(super) fn use_theme(&mut self, window: u32, node: mosaic_scene::NodeId, level: &Level) {
        let Some(at) = &level.theme else { return };
        let id = self.theme_of_part(window, at);
        self.scene_of(window).use_theme(node, id);
    }

    /// The same for what a call gives the root of a component, with the layer of its styles there.
    pub(super) fn use_theme_around(
        &mut self,
        window: u32,
        node: mosaic_scene::NodeId,
        layer: u8,
        level: &Level,
    ) {
        let Some(at) = &level.theme else { return };
        let id = self.theme_of_part(window, at);
        let scene = self.scene_of(window);
        scene.use_theme_around(node, u32::from(layer), id);
    }

    fn theme_of_part(&mut self, window: u32, at: &ThemeAt) -> Option<mosaic_scene::ThemeId> {
        let theme = at.theme.get()?;
        let pile = self.stacks.alone(theme.id, theme.dark);
        let pile = self.stacks.sized(pile, self.step());
        Some(self.scene_theme(window, pile))
    }

    /// Tells the scene of a window what themes make of each other.
    pub(super) fn show_laid(&mut self, window: u32) {
        let program = self.program.clone();
        if program.laid.is_empty() {
            return;
        }
        let of_window = self.window_pile(window);
        let mut laid = Vec::with_capacity(program.laid.len());
        for of in &program.laid {
            let [around, theme, gives] =
                [of.around, of.theme, (of.gives, None)].map(|(id, form)| {
                    let pile = self.stacks.alone(id, form);
                    self.stacks.sized(pile, self.step())
                });
            let [theme, gives] = [theme, gives].map(|pile| self.scene_theme(window, pile));
            if around == of_window {
                laid.push([mosaic_scene::ThemeId::WINDOW, theme, gives]);
            }
            laid.push([self.scene_theme(window, around), theme, gives]);
        }
        self.scene_of(window).set_laid(laid);
    }

    fn scene_theme(&mut self, window: u32, pile: PileId) -> mosaic_scene::ThemeId {
        let table = self.table(pile);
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

/// Makes the value of a token larger, a length or the size and the lines of a font, as [`mosaic_ir::stacks::make_larger`] does it for the others.
fn make_larger(program: &Program, ty: TyId, value: &mut Value, step: u8) {
    match value {
        Value::Float(length) => *length = sized(*length, step),
        Value::Struct(parts) => {
            let Ty::Struct(id, _) = program.types.get(ty) else {
                return;
            };
            let fields = &program.structs[*id].fields;
            let size = fields.iter().position(|field| field.name == "size");
            let Some(Value::Float(size)) = size.map(|at| parts[at].clone()) else {
                return;
            };
            let mut new = parts.to_vec();
            for (field, part) in fields.iter().zip(&mut new) {
                if matches!(field.name.as_str(), "size" | "line")
                    && let Value::Float(length) = part
                {
                    *length = font_sized(*length, size, step);
                }
            }
            *value = Value::Struct(new.into());
        }
        _ => {}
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
