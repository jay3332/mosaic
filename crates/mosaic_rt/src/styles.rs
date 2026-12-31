//! Styles and themes: the static tables of the program, and what a scene knows of them.
//!
//! A program numbers its tokens, but says nothing about what they are: that follows from the properties that use them. So the tokens of a scene
//! are pairs of a token and a use, and a scene hears of one when a style needs it for the first time.

use std::collections::HashMap;

use mosaic_abi::{Interaction, PropId, ValueKind};
use mosaic_scene::{Cond, Motion, Scene, StyleDef, StyleId, StyleRule, StyleValue, Value};

use crate::abi::{self, App, Prop};
use crate::convert::{large, small, transition, wants_motion};

/// What a scene looks up in a theme.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Use {
    /// A token as a value of this kind.
    Token(u16, ValueKind),
    /// The constant with this number, a transition that takes its motion from the theme. It is for views that leave, or for those that come.
    Transition(u32, bool),
}

/// What is known of a style after its first use.
#[derive(Debug)]
struct Style {
    at: *mut abi::Style,
    /// What each slot is for; nothing for conditions.
    slots: Box<[Option<PropId>]>,
}

impl Drop for Style {
    fn drop(&mut self) {
        // The program can start again, with another list of styles.
        // SAFETY: the program lends its styles for good.
        unsafe { (*self.at).id = 0 };
    }
}

/// The styles, themes and constants of the program, for all windows.
pub(crate) struct Sheet {
    app: &'static App,
    styles: Vec<Style>,
    uses: Vec<Use>,
    numbers: HashMap<Use, u32>,
    constants: Vec<Value>,
}

/// What one scene knows.
#[derive(Default)]
pub(crate) struct Known {
    /// By the number of the style.
    styles: Vec<Option<StyleId>>,
    /// The themes of parts of the window: a place in `mos_app.themes`, and what the scene calls it.
    pub themes: Vec<(u16, mosaic_scene::ThemeId)>,
    /// The theme of the window.
    pub theme: u16,
    /// The scene knows what themes make of each other.
    has_laid: bool,
    /// The root of the window has the style for everything in it.
    has_outermost: bool,
    /// How many uses the scene has values for.
    uses: usize,
}

fn prop_id(number: u8) -> Option<PropId> {
    PropId::from_u8(number)
}

impl Sheet {
    pub fn new(app: &'static App) -> Self {
        Self {
            app,
            styles: Vec::new(),
            uses: Vec::new(),
            numbers: HashMap::new(),
            constants: vec![Value::Unset; usize::from(app.constant_count)],
        }
    }

    fn constant_at(&self, number: u32) -> *const std::ffi::c_void {
        // SAFETY: the program has as many as it says, and they never change.
        let all = unsafe { abi::slice(self.app.constants, usize::from(self.app.constant_count)) };
        all.get(number as usize)
            .copied()
            .unwrap_or(std::ptr::null())
    }

    /// The constant with a number. It is made once, so that all who use it share it.
    fn constant(&mut self, number: u32, tag: u8, kind: ValueKind) -> Value {
        let at = self.constant_at(number);
        let Some(kept) = self.constants.get_mut(number as usize) else {
            return Value::Unset;
        };
        if matches!(kept, Value::Unset) || !kept.fits(kind) {
            // SAFETY: the program uses a constant only for what it is.
            *kept = unsafe { large(kind, tag, at) };
        }
        kept.clone()
    }

    /// The number of a use in the themes of scenes.
    pub fn number(&mut self, wanted: Use) -> u32 {
        *self.numbers.entry(wanted).or_insert_with(|| {
            self.uses.push(wanted);
            self.uses.len() as u32 - 1
        })
    }

    /// The value of a token in a theme.
    pub fn value(&mut self, theme: u16, wanted: Use) -> Value {
        match wanted {
            Use::Token(token, kind) => {
                let Some(prop) = self.token(theme, token) else {
                    return Value::Unset;
                };
                match prop.from {
                    abi::LARGE => self.constant(prop.bits, prop.tag, kind),
                    // Tokens are lengths, not sizes that depend on something.
                    _ if kind == ValueKind::Extent => small(kind, 3, prop.bits),
                    _ => small(kind, prop.tag, prop.bits),
                }
            }
            Use::Transition(constant, leaves) => {
                let at = self.constant_at(constant).cast::<abi::Transition>();
                // SAFETY: `prop` found out that this is a transition.
                let Some(made) = (unsafe { at.as_ref() }) else {
                    return Value::Unset;
                };
                let usual = self.usual_motion(theme, leaves);
                // SAFETY: as above.
                Value::Transition(unsafe { transition(made, usual) }.into())
            }
        }
    }

    fn token(&self, theme: u16, token: u16) -> Option<Prop> {
        // SAFETY: the program has as many themes and tokens as it says, and they never change.
        let theme = unsafe { abi::slice(self.app.themes, usize::from(self.app.theme_count)) }
            .get(usize::from(theme))?;
        let tokens = unsafe { abi::slice(theme.tokens, usize::from(self.app.token_count)) };
        tokens.get(usize::from(token)).copied()
    }

    /// The motion of transitions that don't say their own.
    pub fn usual_motion(&mut self, theme: u16, leaves: bool) -> Motion {
        let token = if leaves {
            self.app.exit_motion
        } else {
            self.app.enter_motion
        };
        match self.named(theme, token, ValueKind::Motion) {
            Value::Motion(motion) => *motion,
            _ => Motion::Instant,
        }
    }

    /// The value of a token that the program names in `mos_app`, where 0 is none and 1 the first one.
    fn named(&mut self, theme: u16, token: u16, kind: ValueKind) -> Value {
        match token.checked_sub(1) {
            Some(token) => self.value(theme, Use::Token(token, kind)),
            None => Value::Unset,
        }
    }

    /// Whether a theme is a dark one.
    pub fn is_dark(&self, theme: u16) -> bool {
        // SAFETY: as in `token`.
        let themes = unsafe { abi::slice(self.app.themes, usize::from(self.app.theme_count)) };
        themes.get(usize::from(theme)).is_some_and(|t| t.dark)
    }

    fn prop(&mut self, prop: &Prop) -> Option<(PropId, StyleValue)> {
        let id = prop_id(prop.prop)?;
        let kind = id.kind();
        let value = match prop.from {
            abi::LARGE if kind == ValueKind::Transition && self.wants_motion(prop.bits) => {
                let leaves = id == PropId::Exit;
                StyleValue::Token(self.number(Use::Transition(prop.bits, leaves)))
            }
            abi::LARGE => StyleValue::Const(self.constant(prop.bits, prop.tag, kind)),
            abi::TOKEN => StyleValue::Token(self.number(Use::Token(prop.bits as u16, kind))),
            abi::SLOT => StyleValue::Slot(prop.bits as u8),
            _ => StyleValue::Const(small(kind, prop.tag, prop.bits)),
        };
        Some((id, value))
    }

    fn wants_motion(&self, constant: u32) -> bool {
        let at = self.constant_at(constant).cast::<abi::Transition>();
        // SAFETY: the caller knows that the constant is a transition.
        unsafe { at.as_ref() }.is_some_and(wants_motion)
    }

    /// The parts of a style as the scene takes them.
    fn define(&mut self, style: &abi::Style) -> StyleDef {
        // SAFETY: styles are static data with as many parts as they say.
        let (base, rules) = unsafe {
            (
                abi::slice(style.props, usize::from(style.prop_count)),
                abi::slice(style.rules, usize::from(style.rule_count)),
            )
        };
        StyleDef {
            base: base.iter().filter_map(|prop| self.prop(prop)).collect(),
            rules: rules
                .iter()
                .map(|rule| StyleRule {
                    // SAFETY: as above; a condition is followed by its parts.
                    cond: unsafe { cond(&mut { rule.cond }) },
                    values: unsafe { abi::slice(rule.props, usize::from(rule.count)) }
                        .iter()
                        .filter_map(|prop| self.prop(prop))
                        .collect(),
                })
                .collect(),
        }
    }

    /// The number of a style, which it gets here when it is new.
    ///
    /// # Safety
    /// `style` is a style of the program.
    pub unsafe fn style(&mut self, style: *mut abi::Style) -> u32 {
        // SAFETY: the program lends its style, and only this library changes `id`.
        unsafe {
            if (*style).id == 0 {
                let slots = slots(&*style);
                self.styles.push(Style { at: style, slots });
                (*style).id = self.styles.len() as u32;
            }
            (*style).id
        }
    }

    /// What a slot is for. The root of a window has no style, which is number 0.
    pub fn slot(&self, style: u32, slot: u8) -> Option<PropId> {
        let style = self.styles.get((style as usize).checked_sub(1)?)?;
        style.slots.get(usize::from(slot)).copied().flatten()
    }

    /// Makes a style known to a scene.
    pub fn show(&mut self, style: u32, known: &mut Known, scene: &mut Scene) -> StyleId {
        let at = style as usize - 1;
        if let Some(Some(id)) = known.styles.get(at) {
            return *id;
        }
        // SAFETY: styles live as long as the program.
        let def = self.define(unsafe { &*self.styles[at].at });
        let id = scene.define_style(def);
        if known.styles.len() <= at {
            known.styles.resize(at + 1, None);
        }
        known.styles[at] = Some(id);
        id
    }

    fn values(&mut self, theme: u16) -> Vec<Value> {
        (0..self.uses.len())
            .map(|at| self.value(theme, self.uses[at]))
            .collect()
    }

    /// Gives a scene the values of everything that its styles use. Call it before the scene looks at styles that are new.
    pub fn catch_up(&mut self, known: &mut Known, scene: &mut Scene) {
        if known.uses == self.uses.len() {
            return;
        }
        known.uses = self.uses.len();
        scene.set_theme(self.values(known.theme), self.is_dark(known.theme));
        self.show_parts(known, scene);
    }

    /// Gives a scene the values of the themes of parts, for the size of text and the contrast that the window has.
    fn show_parts(&mut self, known: &Known, scene: &mut Scene) {
        for &(theme, id) in &known.themes {
            let theme = self.in_size_of(theme, known.theme);
            scene.change_theme(id, self.values(theme), self.is_dark(theme));
        }
    }

    /// A theme that a part of a window has, with text of the size and the contrast that it has in another theme, that of the window.
    pub fn in_size_of(&self, theme: u16, window: u16) -> u16 {
        theme + self.size_of(window)
    }

    /// Where the themes begin that have text of the size and the contrast of this one.
    fn size_of(&self, theme: u16) -> u16 {
        let size = theme.checked_div(self.app.size_themes).unwrap_or(0);
        size * self.app.size_themes
    }

    fn laid(&self) -> &'static [abi::Laid] {
        // SAFETY: the program has as many as it says, and they never change.
        unsafe { abi::slice(self.app.laid, usize::from(self.app.laid_count)) }
    }

    /// The theme inside of parts with their own, the innermost first, of a window with this one.
    pub fn inside(&self, window: u16, parts: Vec<u16>) -> u16 {
        let size = self.size_of(window);
        let on = |around, theme| {
            let laid = self.laid().iter();
            let mut found = laid.filter(|laid| laid.around == around && laid.theme == theme);
            found.next().map_or(theme, |laid| laid.gives)
        };
        size + parts.into_iter().rev().fold(window - size, on)
    }

    /// Tells a scene what themes make of each other, if it has any for parts.
    fn show_laid(&mut self, known: &mut Known, scene: &mut Scene) {
        if self.app.laid_count == 0 {
            return;
        }
        known.has_laid = true;
        let of_window = known.theme - self.size_of(known.theme);
        let mut all = Vec::new();
        for laid in self.laid() {
            let [theme, gives] =
                [laid.theme, laid.gives].map(|theme| self.known_theme(theme, known, scene));
            if laid.around == of_window {
                all.push([mosaic_scene::ThemeId::WINDOW, theme, gives]);
            }
            all.push([self.known_theme(laid.around, known, scene), theme, gives]);
        }
        scene.set_laid(all);
    }

    /// What the root of a window says for everything in it.
    fn outermost(&mut self) -> StyleDef {
        let values = [
            (PropId::Color, self.app.color_token),
            (PropId::Font, self.app.font_token),
            (PropId::FocusRing, self.app.focus_token),
        ];
        let base = (values.into_iter())
            .filter_map(|(prop, token)| {
                let wanted = Use::Token(token.checked_sub(1)?, prop.kind());
                Some((prop, StyleValue::Token(self.number(wanted))))
            })
            .collect();
        StyleDef {
            base,
            rules: Vec::new(),
        }
    }

    /// Changes the theme of a window.
    pub fn use_theme(&mut self, theme: u16, known: &mut Known, scene: &mut Scene) {
        let before = std::mem::replace(&mut known.theme, theme);
        if !std::mem::replace(&mut known.has_outermost, true) {
            let style = scene.define_style(self.outermost());
            scene.add_layer(scene.root(), style);
        }
        known.uses = self.uses.len();
        scene.set_theme(self.values(theme), self.is_dark(theme));
        if self.in_size_of(0, before) != self.in_size_of(0, theme) {
            self.show_parts(known, scene);
        }
        if known.has_laid {
            self.show_laid(known, scene);
        }
        let (surface, settle) = (self.app.surface_token, self.app.settle_token);
        if let Value::Color(surface) = self.named(theme, surface, ValueKind::Color) {
            scene.set_backdrop(surface);
        }
        if let Value::Motion(settle) = self.named(theme, settle, ValueKind::Motion) {
            scene.set_settle_motion(*settle);
        }
    }

    /// What a scene calls a theme for a part of it.
    pub fn part_theme(
        &mut self,
        theme: u16,
        known: &mut Known,
        scene: &mut Scene,
    ) -> mosaic_scene::ThemeId {
        if !known.has_laid {
            self.show_laid(known, scene);
        }
        self.known_theme(theme, known, scene)
    }

    fn known_theme(
        &mut self,
        theme: u16,
        known: &mut Known,
        scene: &mut Scene,
    ) -> mosaic_scene::ThemeId {
        if let Some((_, id)) = known.themes.iter().find(|(other, _)| *other == theme) {
            return *id;
        }
        let shown = self.in_size_of(theme, known.theme);
        let id = scene.define_theme(self.values(shown), self.is_dark(shown));
        known.themes.push((theme, id));
        id
    }
}

/// Reads a condition and moves behind it.
///
/// # Safety
/// The parts of each condition follow it.
unsafe fn cond(at: &mut *const abi::Cond) -> Cond {
    // SAFETY: the caller promises that there is a condition here, and as many after it as it says.
    let c = unsafe {
        let c = **at;
        *at = at.add(1);
        c
    };
    let parts = |at: &mut *const abi::Cond| {
        // SAFETY: as above.
        (0..c.which)
            .map(|_| unsafe { cond(at) })
            .collect::<Vec<_>>()
    };
    match c.what {
        // A number that nobody knows never holds.
        0 => Interaction::from_u8(c.which).map_or(Cond::Any(Vec::new()), Cond::Interaction),
        1 => Cond::Dark,
        2 => Cond::ReducedMotion,
        3 => Cond::SelfWidth(c.from, c.below),
        4 => Cond::WindowWidth(c.from, c.below),
        5 => Cond::Slot(c.which),
        // SAFETY: as above.
        6 => Cond::Not(Box::new(unsafe { cond(at) })),
        7 => Cond::All(parts(at)),
        9 => Cond::CanHover,
        _ => Cond::Any(parts(at)),
    }
}

/// What each slot of a style is for.
fn slots(style: &abi::Style) -> Box<[Option<PropId>]> {
    let mut slots = vec![None; usize::from(style.slot_count)];
    // SAFETY: as in `Sheet::define`.
    let (base, rules) = unsafe {
        (
            abi::slice(style.props, usize::from(style.prop_count)),
            abi::slice(style.rules, usize::from(style.rule_count)),
        )
    };
    let in_rules = rules
        .iter()
        .flat_map(|rule| unsafe { abi::slice(rule.props, usize::from(rule.count)) });
    for prop in base.iter().chain(in_rules).filter(|p| p.from == abi::SLOT) {
        if let Some(slot) = slots.get_mut(prop.bits as usize) {
            *slot = prop_id(prop.prop);
        }
    }
    slots.into()
}
