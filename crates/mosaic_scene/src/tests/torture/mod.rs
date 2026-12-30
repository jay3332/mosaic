//! Everything at once: a program that does anything it may at any moment, somebody who presses, types and scrolls at
//! random, and a window that changes. After each frame a list of facts has to hold, the window has to look as if all
//! of it had been painted, and once nothing moves anymore, as if a new scene had been made of the same views.
//!
//! Each step has random numbers of its own, so steps can be left out. A failure is reported with the few that are
//! needed for it.
//!
//! `MOSAIC_THOROUGH` multiplies the number of cases, `MOSAIC_FROM` is the seed of the first one, and `MOSAIC_FAILURES`
//! says how many may fail before it stops. `MOSAIC_SEED` runs one case, and with `MOSAIC_DUMP` its log has the tree
//! after every step; `MOSAIC_MARKS` prints everything that is painted in a terminal. The window of every eighth case is
//! that of a terminal, unless `MOSAIC_TERMINAL` is 0 or 1.

mod facts;
mod made;
mod program;
mod terminal;
mod values;

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};

use mosaic_paint::{Pixmap, Renderer};

use super::{difference_beyond, save};
use crate::node::NodeId;
use crate::test_util::Random;
use crate::{
    AssistAction, Button, DropItem, Frame, Input, Key, Modifiers, NamedKey, Point, PointerAction,
    PointerKind, Scene, Size, System,
};
use program::{Program, note};
use terminal::{CELL, Terminal};
use values::{one_in, pick};

/// A window with everything around it.
struct Stage {
    scene: Scene,
    program: Program,
    pixels: Pixmap,
    renderer: Renderer,
    /// Instead of pixels, if the window is that of a terminal.
    terminal: Option<Terminal>,
    now: f64,
    /// By how much colors may be different from painting everything: only edges of turned or scaled views that moved.
    allowed: u8,
    /// Whether some pixels may still be of a picture that wasn't compared.
    unsure: bool,
    size: (f32, f32),
    scale: f32,
    /// Where the mouse was last.
    mouse: Point,
    down: Vec<(PointerKind, i32, Button, Point)>,
    /// What the accessibility tree was, from the updates.
    access: Option<Access>,
    frames: usize,
}

/// The accessibility tree of somebody who only hears of changes.
#[derive(Default)]
struct Access {
    items: std::collections::HashMap<NodeId, crate::AccessNode>,
    focus: Option<NodeId>,
}

/// The backdrop may be one that shows what was there before.
fn clear(pixels: &mut Pixmap, area: mosaic_paint::IRect) {
    let width = pixels.width() as usize;
    for row in area.top..area.bottom {
        let from = row as usize * width;
        pixels.pixels_mut()[from + area.left as usize..from + area.right as usize].fill(0);
    }
}

fn fonts(terminal: bool) -> mosaic_text::FontDb {
    if terminal {
        terminal::fonts()
    } else {
        super::fonts()
    }
}

impl Stage {
    fn new(random: &mut Random, terminal: bool) -> Self {
        let mut scene = Scene::new(fonts(terminal));
        let (any, lists) = (one_in(random, 3), one_in(random, 3));
        let program = Program::new(&mut scene, random, any, lists);
        let mut stage = Self {
            scene,
            program,
            pixels: Pixmap::new(1, 1),
            renderer: Renderer::new(),
            terminal: terminal.then(Terminal::default),
            now: 0.0,
            allowed: 0,
            unsure: false,
            size: (
                120.0 + random.below(100) as f32,
                100.0 + random.below(80) as f32,
            ),
            scale: pick(random, &[1.0, 1.0, 1.0, 1.5, 2.0]),
            mouse: Point::default(),
            down: Vec::new(),
            access: one_in(random, 3).then(Access::default),
            frames: 0,
        };
        stage.resize([0.0; 4]);
        stage
    }

    fn input(&mut self, input: Input) -> bool {
        note!(self.program, "{input:?}");
        self.scene.input(input, &mut self.program)
    }

    fn resize(&mut self, insets: [f32; 4]) {
        let mut size = Size::new(self.size.0, self.size.1);
        if self.terminal.is_some() {
            let whole = |v: f32, cell: i32| (v / cell as f32).round() * cell as f32;
            size = Size::new(whole(size.width, CELL.0), whole(size.height, CELL.1));
            self.scale = 1.0;
        }
        self.input(Input::Resize {
            size,
            scale: self.scale,
            insets,
        });
    }

    /// Brings the window up to date the way a real one is.
    fn frame(&mut self) -> Result<Frame, String> {
        self.frames += 1;
        note!(self.program, "frame at {}", self.now);
        let frame = self.scene.frame(self.now, &mut self.program);
        note!(self.program, "  {frame:?}");
        let window = self.scene.window.pixels();
        let (width, height) = (window.width() as u32, window.height() as u32);
        if (self.pixels.width(), self.pixels.height()) != (width, height) {
            self.pixels = Pixmap::new(width, height);
            self.pixels.pixels_mut().fill(0xffff_00ff);
        }
        if let Some(terminal) = &mut self.terminal {
            terminal.fit(&self.scene);
        }
        for step in &frame.moves {
            if !window.contains(&step.area) {
                return Err(format!("{step:?} is outside of {window:?}"));
            }
            match &mut self.terminal {
                Some(terminal) => terminal.shift(step)?,
                None => step.apply(&mut self.pixels),
            }
        }
        for &area in &frame.damage {
            if area.is_empty() || !window.contains(&area) {
                return Err(format!("{area:?} isn't in {window:?}"));
            }
            if let Some(terminal) = &mut self.terminal {
                terminal.paint(&self.scene, area);
                continue;
            }
            clear(&mut self.pixels, area);
            let mut painter = self.renderer.paint(&mut self.pixels, area);
            self.scene.paint(&mut painter, area);
        }
        let turns = |ix| {
            let node = &self.scene.nodes[ix];
            let more = node.extra();
            node.look.transforms()
                || more.is_some_and(|e| (e.scale, e.rotate, e.stretch) != (1.0, 0.0, (1.0, 1.0)))
        };
        // Wide blurs are calculated with larger pixels, which don't move along.
        let is_wide = |blur: f32| blur * self.scene.window.scale >= 6.0;
        let blurs = |ix: u32| is_wide(self.scene.nodes[ix].look.blur);
        let shades = |ix: u32| {
            let shadow = &self.scene.nodes[ix].look.shadow;
            shadow.iter().any(|all| all.iter().any(|s| is_wide(s.blur)))
        };
        if !frame.moves.is_empty() {
            if self.scene.nodes.alive().any(blurs) {
                self.allowed = 3;
            } else if self.scene.nodes.alive().any(|ix| turns(ix) || shades(ix)) {
                self.allowed = self.allowed.max(1);
            }
            // A color of a gradient can end between two pixels, and rounding decides which of them it reaches.
            let ends =
                |ix: u32| matches!(self.scene.nodes[ix].look.background, crate::Fill::Paint(_));
            self.unsure |= self.scene.nodes.alive().any(|ix| turns(ix) && ends(ix));
        }
        if frame.damage.contains(&window) {
            self.allowed = 0;
        }
        // It may be gone when somebody looks, and nobody knows for sure what it has covered.
        self.unsure |= facts::is_enormous(&self.scene);
        facts::of_frame(&self.scene, &self.program)?;
        self.hear_access()?;
        Ok(frame)
    }

    /// What the changes of the accessibility tree add up to is the tree.
    fn hear_access(&mut self) -> Result<(), String> {
        let Some(known) = &mut self.access else {
            return Ok(());
        };
        if !self.scene.is_settled() {
            // As in `looks_right`.
            return Ok(());
        }
        if let Some(update) = self.scene.access_update() {
            for node in update.removed {
                known.items.remove(&node);
            }
            for item in update.changed {
                known.items.insert(item.node, item);
            }
            known.focus = Some(update.focus);
        }
        let tree = self.scene.access_tree();
        for item in &tree.items {
            let known = known.items.get(&item.node);
            if known != Some(item) {
                let (item, known) = (format!("{:?}", Some(item)), format!("{known:?}"));
                return Err(format!(
                    "updates: {}",
                    facts::first_difference(&item, &known)
                ));
            }
        }
        if known.items.len() != tree.items.len() || known.focus != Some(tree.focus) {
            return Err(format!("{:?} and {:?}", known.items, tree));
        }
        Ok(())
    }

    fn whole(scene: &mut Scene, renderer: &mut Renderer) -> Pixmap {
        let window = scene.window.pixels();
        let mut pixels = Pixmap::new(window.width() as u32, window.height() as u32);
        let mut painter = renderer.paint(&mut pixels, window);
        scene.paint(&mut painter, window);
        drop(painter);
        pixels
    }

    fn looks_right(&mut self) -> Result<(), String> {
        if facts::is_enormous(&self.scene) {
            return Ok(());
        }
        if !self.scene.is_settled() {
            // Something changed when a drawing asked for a picture. The next frame shows it.
            return Ok(());
        }
        let unsure = std::mem::take(&mut self.unsure);
        if let Some(terminal) = &mut self.terminal {
            let whole = Terminal::of(&self.scene);
            if unsure {
                *terminal = whole;
                return Ok(());
            }
            return match terminal.difference(&whole) {
                Some(what) => Err(format!("damage: {what}")),
                None => Ok(()),
            };
        }
        let whole = Self::whole(&mut self.scene, &mut self.renderer);
        if unsure {
            self.pixels = whole;
            return Ok(());
        }
        match difference_beyond(&self.pixels, &whole, self.allowed) {
            Some(what) => {
                save("wrong", &self.pixels);
                save("right", &whole);
                Err(format!("damage: {what}"))
            }
            None => Ok(()),
        }
    }

    /// Does one of the things that can happen.
    fn step(&mut self, seed: u64) -> Result<(), String> {
        self.program.random = Random::new(seed);
        self.program.budget = 4;
        match self.program.random.below(20) {
            0..=8 => self.program.act(&mut self.scene),
            9..=13 => self.point(),
            14..=15 => self.press_key(),
            16 => self.type_something(),
            17 => self.change_window(),
            _ => self.pass_time(),
        }
        facts::of_tree(&self.scene, &self.program)?;
        let r = &mut self.program.random;
        if one_in(r, 4) {
            return Ok(());
        }
        self.now += pick(r, &[0.0, 5.0, 16.0, 16.0, 16.0, 100.0]);
        self.frame()?;
        if one_in(&mut self.program.random, 2) {
            self.looks_right()?;
        }
        Ok(())
    }

    /// Lets everything come to rest, and compares it with the same views in a new scene.
    fn rest(&mut self) -> Result<(), String> {
        self.program.budget = 0;
        self.program.wake = None;
        note!(self.program, "rest");
        // First what goes on without anybody doing something.
        for (kind, id, ..) in std::mem::take(&mut self.down) {
            self.point_with(PointerAction::Cancel, kind, id, Button::Primary, self.mouse);
        }
        if self.scene.focused().is_some_and(|n| self.is_field(n)) {
            // Its caret blinks.
            self.scene.focus(None, false);
        }
        let mut frames = 0;
        let mut reduced = false;
        loop {
            if self.scene.scrolls_at_edge() {
                // What is held there scrolls until the end, however long the list is, and by 100ms in each frame at most.
                self.input(Input::DragOver(None));
            }
            self.now += 700.0;
            let frame = self.frame()?;
            // A finger that will be there for long enough in some billion years isn't worth waiting for.
            if frame.next.is_none_or(|next| next >= 1e300) {
                if frame.next.is_none() || reduced {
                    break;
                }
                // Neither is something that began then.
                reduced = true;
                self.scene.set_still(true);
            }
            frames += 1;
            if self.scene.focused().is_some_and(|n| self.is_field(n)) {
                self.scene.focus(None, false);
            }
            if frames > 40 && !reduced {
                // Something may repeat forever.
                reduced = true;
                self.scene.set_still(true);
            }
            if frames > 60 {
                let kept = self.scene.kept_motions();
                return Err(format!("never comes to rest: {frame:?} {kept:?}"));
            }
        }
        self.looks_right()?;
        facts::of_rest(&mut self.scene, &self.program)?;

        // Then what depends on the past.
        self.input(Input::DragOver(None));
        for kind in [PointerKind::Mouse, PointerKind::Pen] {
            self.point_with(PointerAction::Leave, kind, 0, Button::Primary, self.mouse);
        }
        self.scene.focus(None, false);
        crate::edit::deselect(&mut self.scene);
        self.scene.set_still(true);
        // Views that repeat how they came forever have done so since they were made, or not at all.
        let reduced = std::mem::replace(&mut self.scene.reduced_motion, false);
        self.scene.set_reduced_motion(true);
        for _ in 0..4 {
            self.now += 3000.0;
            // A layer that goes gives it back.
            self.scene.focus(None, false);
            self.frame()?;
        }
        self.looks_right()?;
        let fonts = fonts(self.terminal.is_some());
        if let Some((mut new, same)) = facts::again(&mut self.scene, &self.program, fonts) {
            let mut quiet = Quiet(&self.program, &same);
            let mut now = 0.0;
            for _ in 0..4 {
                new.frame(now, &mut quiet);
                new.focus(None, false);
                facts::copy_places(&self.scene, &mut new, &same);
                now += 3000.0;
            }
            new.frame(now, &mut quiet);
            if facts::is_enormous(&self.scene) {
                return self.go_on(reduced);
            }
            facts::compare(&self.scene, &new, &same)?;
            if self.terminal.is_some() {
                let (here, there) = (Terminal::of(&self.scene), Terminal::of(&new));
                if let Some(what) = here.difference(&there) {
                    return Err(format!("from scratch: {what}"));
                }
                return self.go_on(reduced);
            }
            let here = Self::whole(&mut self.scene, &mut self.renderer);
            let there = Self::whole(&mut new, &mut self.renderer);
            if let Some(what) = difference_beyond(&here, &there, 0) {
                save("wrong", &here);
                save("right", &there);
                let moved = facts::moved(&self.scene, &new, &same);
                return Err(format!("from scratch: {what}\n{moved}"));
            }
        }
        self.go_on(reduced)
    }

    /// After a rest.
    fn go_on(&mut self, reduced: bool) -> Result<(), String> {
        self.scene.set_reduced_motion(reduced);
        self.scene.set_still(false);
        Ok(())
    }

    fn is_field(&self, node: NodeId) -> bool {
        self.scene.kind(node) == Some(mosaic_abi::NodeKind::TextInput)
    }

    // What people do.

    fn position(&mut self, near: Point) -> Point {
        let any = self.program.any;
        let r = &mut self.program.random;
        match r.below(10) {
            0..=4 => Point::new(
                near.x + r.below(31) as f32 - 15.0,
                near.y + r.below(31) as f32 - 15.0,
            ),
            5 if any => Point::new(values::wild(r), values::wild(r)),
            5 => Point::new(-20.0, 500.0),
            _ => Point::new(
                r.below(self.size.0 as u32) as f32 + 0.5,
                r.below(self.size.1 as u32) as f32 + 0.5,
            ),
        }
    }

    fn time(&mut self) -> f64 {
        let r = &mut self.program.random;
        match r.below(12) {
            0 => self.now - 50.0,
            1 => self.now + 300.0,
            2 if self.program.any => pick(
                r,
                &[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 1e300],
            ),
            _ => self.now + f64::from(r.below(10)),
        }
    }

    fn modifiers(&mut self) -> Modifiers {
        let r = &mut self.program.random;
        Modifiers {
            shift: one_in(r, 4),
            control: one_in(r, 6),
            alt: one_in(r, 12),
            meta: one_in(r, 12),
        }
    }

    fn point_with(
        &mut self,
        action: PointerAction,
        kind: PointerKind,
        id: i32,
        button: Button,
        position: Point,
    ) {
        let time = self.time();
        let modifiers = self.modifiers();
        self.input(Input::Pointer {
            time,
            action,
            position,
            kind,
            id,
            button,
            pressure: 0.5,
            modifiers,
        });
    }

    fn point(&mut self) {
        let r = &mut self.program.random;
        let kind = pick(
            r,
            &[
                PointerKind::Mouse,
                PointerKind::Mouse,
                PointerKind::Touch,
                PointerKind::Pen,
            ],
        );
        let id = match kind {
            PointerKind::Touch => 1 + r.below(2) as i32,
            _ => 0,
        };
        let button = pick(
            r,
            &[
                Button::Primary,
                Button::Primary,
                Button::Primary,
                Button::Secondary,
                Button::Middle,
            ],
        );
        let what = r.below(16);
        let place = self.down.iter().position(|d| (d.0, d.1) == (kind, id));
        match (what, place) {
            (0..=1, _) => {
                let position = self.position(self.mouse);
                let delta = self.position(Point::default());
                let (time, modifiers) = (self.time(), self.modifiers());
                let precise = one_in(&mut self.program.random, 2);
                self.input(Input::Wheel {
                    time,
                    position,
                    delta,
                    precise,
                    modifiers,
                });
            }
            (2, _) => {
                // A click without a frame in between.
                let position = self.position(self.mouse);
                for action in [PointerAction::Down, PointerAction::Up] {
                    self.point_with(action, kind, id, button, position);
                }
                self.down.retain(|d| (d.0, d.1, d.2) != (kind, id, button));
            }
            (3, _) => self.point_with(PointerAction::Leave, kind, id, button, self.mouse),
            (4, _) => {
                self.point_with(PointerAction::Cancel, kind, id, button, self.mouse);
                self.down.retain(|d| (d.0, d.1) != (kind, id));
            }
            (5, _) => {
                let position = self.position(self.mouse);
                let over = (!one_in(&mut self.program.random, 3)).then_some(position);
                self.input(Input::DragOver(over));
            }
            (6, _) => {
                let position = self.position(self.mouse);
                let items = vec![DropItem::Text("dropped".into())];
                self.input(Input::Drop { position, items });
            }
            (7, _) => self.assist(),
            (_, None) if what < 12 => {
                let position = self.position(self.mouse);
                self.mouse = position;
                self.down.push((kind, id, button, position));
                self.point_with(PointerAction::Down, kind, id, button, position);
            }
            (_, Some(at)) if what < 10 => {
                let (_, _, button, last) = self.down.remove(at);
                let position = match one_in(&mut self.program.random, 2) {
                    true => last,
                    false => self.position(last),
                };
                self.point_with(PointerAction::Up, kind, id, button, position);
            }
            (_, at) => {
                let last = at.map_or(self.mouse, |at| self.down[at].3);
                let position = self.position(last);
                if let Some(at) = at {
                    self.down[at].3 = position;
                }
                self.mouse = position;
                self.point_with(PointerAction::Move, kind, id, button, position);
            }
        }
    }

    fn assist(&mut self) {
        let views = self.program.views(&self.scene);
        let r = &mut self.program.random;
        let node = match views.is_empty() || one_in(r, 8) {
            true => u64::from(r.next()),
            false => pick(r, &views).to_u64(),
        };
        let action = pick(
            r,
            &[
                AssistAction::Press,
                AssistAction::Focus,
                AssistAction::Increment,
                AssistAction::Decrement,
                AssistAction::SetText("said".into()),
                AssistAction::ScrollIntoView,
            ],
        );
        self.input(Input::Assist { node, action });
    }

    fn press_key(&mut self) {
        let mut modifiers = self.modifiers();
        let command = match self.scene.system {
            System::Apple => &mut modifiers.meta,
            _ => &mut modifiers.control,
        };
        let r = &mut self.program.random;
        *command |= one_in(r, 4);
        let command = *command;
        let named = match r.below(3) {
            0 => pick(r, &[NamedKey::Tab, NamedKey::Enter, NamedKey::Escape]),
            _ => pick(
                r,
                &[
                    NamedKey::Character,
                    NamedKey::Character,
                    NamedKey::Enter,
                    NamedKey::Tab,
                    NamedKey::Tab,
                    NamedKey::Space,
                    NamedKey::Escape,
                    NamedKey::Backspace,
                    NamedKey::Delete,
                    NamedKey::Up,
                    NamedKey::Down,
                    NamedKey::Left,
                    NamedKey::Right,
                    NamedKey::Home,
                    NamedKey::End,
                    NamedKey::PageUp,
                    NamedKey::PageDown,
                    NamedKey::Insert,
                    NamedKey::Menu,
                    NamedKey::F10,
                ],
            ),
        };
        let text = match named {
            NamedKey::Character => pick(r, &["a", "c", "x", "v", "z", "y", "e", "k", "ä"]),
            NamedKey::Space => " ",
            _ => "",
        };
        let key = Key {
            named,
            text: text.into(),
            base: text.into(),
            modifiers,
            repeated: one_in(r, 5),
            command,
        };
        let time = self.time();
        if !self.input(Input::Key { time, key }) && !text.is_empty() && !command {
            self.input(Input::Text(text.into()));
        }
    }

    fn type_something(&mut self) {
        let r = &mut self.program.random;
        let values = ["", "x", "hello", "a\nb", "é", "👩‍👩‍👧", "שלום", " "];
        let text: crate::Str = pick(r, &values).into();
        let (from, to) = (r.below(8), r.below(8));
        let input = match r.below(6) {
            0 => Input::Text(text),
            1 => Input::Paste(text),
            2 => Input::Select(from, to),
            3 => Input::Replace { from, to, text },
            4 if one_in(r, 2) => {
                Input::PasteItems(vec![DropItem::Picture([0; 4].into()), DropItem::Text(text)])
            }
            4 => Input::PasteItems(vec![DropItem::Picture([0; 4].into())]),
            _ => Input::Compose {
                text,
                over: one_in(r, 3).then(|| (r.below(8), r.below(8))),
                selection: one_in(r, 2).then_some((from, to)),
            },
        };
        self.input(input);
    }

    fn change_window(&mut self) {
        let any = self.program.any;
        let r = &mut self.program.random;
        match r.below(6) {
            0..=1 => {
                self.size = (100.0 + r.below(120) as f32, 80.0 + r.below(100) as f32);
                if any && one_in(r, 4) {
                    self.size = pick(
                        r,
                        &[
                            (0.0, 0.0),
                            (1.0, 100.0),
                            (0.3, 0.3),
                            (150.0, f32::NAN),
                            (-5.0, 80.0),
                        ],
                    );
                }
                let insets = match one_in(r, 3) {
                    true => [10.0, 0.0, 20.0, 5.0],
                    false => [0.0; 4],
                };
                self.resize(insets);
                self.size = (self.size.0.max(1.0), self.size.1.max(1.0));
            }
            2 => {
                self.scale = pick(r, &[1.0, 1.0, 1.25, 1.5, 2.0]);
                if any && one_in(r, 4) {
                    self.scale = pick(r, &[0.0, f32::NAN, 0.1, -1.0]);
                }
                self.resize([0.0; 4]);
            }
            3..=4 => {
                let on = one_in(r, 2);
                self.input(Input::WindowFocus(on));
            }
            _ => {
                let still = one_in(r, 3);
                note!(self.program, "still {still}");
                self.scene.set_still(still);
            }
        }
    }

    fn pass_time(&mut self) {
        let r = &mut self.program.random;
        if one_in(r, 6) {
            self.program.wake = Some(self.now + f64::from(r.below(100)) - 20.0);
        }
        let more = pick(r, &[-100.0, 0.0, 1.0, 30.0, 200.0, 450.0, 2000.0, 1e7]);
        self.now += more;
    }
}

/// Answers for the views of a new scene like the program that has the old ones.
struct Quiet<'a>(&'a Program, &'a [(NodeId, NodeId)]);

impl Quiet<'_> {
    fn variant(&self, node: NodeId) -> u32 {
        let (old, _) = self.1.iter().find(|(_, new)| *new == node).expect("made");
        self.0.made[old].variant
    }
}

impl crate::Host for Quiet<'_> {
    fn event(
        &mut self,
        _: &mut Scene,
        _: NodeId,
        _: mosaic_abi::EventId,
        _: &crate::EventData,
    ) -> bool {
        false
    }

    fn arrange(&mut self, cx: &mut crate::ArrangeCx<'_>, node: NodeId, limits: Size) -> Size {
        let variant = self.variant(node);
        made::arrange(variant, self, cx, limits)
    }

    fn draw(&mut self, node: NodeId, canvas: &mut crate::Canvas<'_>, size: Size) {
        made::draw(self.variant(node), canvas, size);
    }

    fn resized(&mut self, _: &mut Scene, _: NodeId, _: usize, _: Size) {}
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[std::ops::Range<u32>]) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
}

/// How many steps a case has, and after how many everything comes to rest.
const STEPS: u32 = 120;
const REST: u32 = 30;

thread_local! {
    /// Where the last panic of a case was. Nothing while no case runs.
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
    static PLAYS: Cell<bool> = const { Cell::new(false) };
}

/// Lets panics in cases be reported with the case instead of at once: there are many while it is made shorter.
fn catch_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if PLAYS.get() {
                let at = info.location().map(ToString::to_string);
                PLACE.set(at.unwrap_or_default());
            } else {
                before(info);
            }
        }));
    });
}

/// Plays some steps of a case. The error says what is wrong, and the log what happened, if that is wanted.
fn play(seed: u64, steps: &[u32], log: bool) -> Result<usize, (String, Vec<String>)> {
    let mut random = Random::new(seed);
    let terminal = match std::env::var("MOSAIC_TERMINAL").as_deref() {
        Ok(wanted) => wanted == "1",
        Err(_) => seed % 8 == 5,
    };
    let mut stage = Stage::new(&mut random, terminal);
    if log {
        let styles = stage.program.styles.iter().enumerate();
        let styles = styles.map(|(n, style)| format!("style {n}: {style:?}"));
        stage.program.log = Some(styles.collect());
    }
    let mut last = 0;
    catch_panics();
    PLAYS.set(true);
    let done = catch_unwind(AssertUnwindSafe(|| {
        for &step in steps {
            last = step;
            note!(stage.program, "{step}:");
            let done = if step % REST == REST - 1 {
                stage.rest()
            } else {
                stage.step(seed << 16 | u64::from(step))
            };
            if log && std::env::var_os("MOSAIC_DUMP").is_some() {
                let shown = stage.scene.dump(stage.scene.root());
                note!(stage.program, "{shown}");
            }
            done?;
        }
        Ok(())
    }));
    PLAYS.set(false);
    let what = match done {
        Ok(Ok(())) => return Ok(stage.frames),
        Ok(Err(what)) => what,
        Err(panic) => {
            let text = panic.downcast_ref::<String>().cloned();
            let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).into()));
            let at = PLACE.take();
            format!("panic at {at}: {}", text.unwrap_or_default())
        }
    };
    let log = stage.program.log.take().unwrap_or_default();
    // A scene that panicked may be in any state.
    std::mem::forget(stage);
    Err((what, log))
}

/// The first line of a message, without its numbers: what kind of failure it is.
fn class(what: &str) -> String {
    let line = what.lines().next().unwrap_or_default();
    let mut words = line.split(|c: char| !c.is_ascii_alphabetic());
    words.by_ref().take(6).collect::<Vec<_>>().join(" ")
}

/// Leaves out as many steps as possible, as long as the same thing goes wrong.
fn shrink(seed: u64, mut steps: Vec<u32>, wrong: &str) -> Vec<u32> {
    let fails = |steps: &[u32]| {
        play(seed, steps, false).is_err_and(|(what, _)| class(&what) == class(wrong))
    };
    let mut size = steps.len() / 2;
    while size > 0 {
        let mut at = 0;
        while at < steps.len() {
            let mut fewer = steps.clone();
            fewer.drain(at..(at + size).min(steps.len()));
            if fails(&fewer) {
                steps = fewer;
            } else {
                at += size;
            }
        }
        size /= 2;
    }
    steps
}

/// Plays a case, and reports the steps that make it fail.
fn case(seed: u64) -> Result<usize, String> {
    let steps: Vec<u32> = (0..STEPS).collect();
    let (what, _) = match play(seed, &steps, false) {
        Ok(frames) => return Ok(frames),
        Err(wrong) => wrong,
    };
    let steps = shrink(seed, steps, &what);
    let (what, log) = match play(seed, &steps, true) {
        Err(wrong) => wrong,
        Ok(_) => (format!("sometimes: {what}"), Vec::new()),
    };
    Err(format!(
        "seed {seed}, steps {steps:?}\n{}\n{what}",
        log.join("\n")
    ))
}

/// Something from another program was held at the edge of a long list when everything should come to rest.
#[test]
fn a_drag_at_an_edge_ends_before_the_rest() {
    if let Err(what) = case(22774) {
        panic!("{what}");
    }
}

#[test]
fn anything_at_any_time() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    if let Some(seed) = number("MOSAIC_SEED") {
        if let Err(what) = case(seed) {
            panic!("{what}");
        }
        return;
    }
    let times = number("MOSAIC_THOROUGH").unwrap_or(1);
    let from = number("MOSAIC_FROM").unwrap_or(0);
    let most = number("MOSAIC_FAILURES").unwrap_or(1);
    let mut wrong = Vec::new();
    for seed in from..from + 40 * times {
        if let Err(what) = case(seed) {
            wrong.push(what);
            if wrong.len() as u64 >= most {
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
