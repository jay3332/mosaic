//! What is in the window or the terminal: the program, and over it what is wrong, until that is corrected.
//!
//! What is wrong is shown by a program too, `problems.mos`, on a scene of its own, so that it looks the same whatever theme the other has, also if there
//! is no other yet. It says what somebody wants by printing it. While it is there, all that a person does is for it.

use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::{Look, tools::Wrong};
use mosaic_paint::{IRect, Painter};
use mosaic_scene::{Ask, Frame, Input, PointerAction, PointerKind, Scene};
use mosaic_shell::{Event, WindowOptions};

use crate::preview::{Around, Preview};
use crate::source::{Loaded, News, Order, Orders, Trouble};
use crate::world::{Wish, World};

/// A program with everything over it. All times are those of the caller's clock, in ms.
pub struct Shown {
    around: Around,
    /// Makes the world for a program that starts.
    world: Rc<dyn Fn() -> World>,
    program: Option<Preview>,
    /// What lies over it.
    over: Option<Preview>,
    /// What shows problems, once that is ready.
    problems: Option<Loaded>,
    /// What is wrong, also if somebody has put it away.
    trouble: Option<Trouble>,
    /// How large the window is, once somebody has said it.
    resize: Option<Input>,
    /// The next frame has nothing in common with the last one.
    is_new: bool,
    orders: Orders,
    /// In a terminal.
    is_in_cells: bool,
}

impl Shown {
    pub fn new(
        around: Around,
        world: Rc<dyn Fn() -> World>,
        orders: Orders,
        is_in_cells: bool,
    ) -> Self {
        Self {
            around,
            world,
            program: None,
            over: None,
            problems: None,
            trouble: None,
            resize: None,
            is_new: true,
            orders,
            is_in_cells,
        }
    }

    /// Whether there is anything to see.
    pub fn is_something(&self) -> bool {
        self.program.is_some() || self.over.is_some()
    }

    /// Something has come of the files. This fails if the program can't be shown at all.
    pub fn news(&mut self, news: News, now: f64) -> Result<(), Wrong> {
        match news {
            News::Program(loaded) => {
                self.trouble = None;
                self.uncover();
                match &mut self.program {
                    Some(program) => program.load(*loaded, &*self.world, now)?,
                    None => {
                        let mut program =
                            Preview::start(*loaded, self.around.clone(), &*self.world, now)?;
                        if let Some(resize) = &self.resize {
                            program.input(resize.clone());
                        }
                        self.program = Some(program);
                    }
                }
                self.is_new = true;
                self.look_for_stop(now);
            }
            News::Trouble(trouble) => {
                self.trouble = Some(trouble);
                self.cover(now);
            }
            News::Problems(loaded) => {
                self.problems = Some(*loaded);
                self.cover(now);
            }
        }
        Ok(())
    }

    /// Lays what is wrong over the program.
    fn cover(&mut self, now: f64) {
        let (Some(loaded), Some(trouble)) = (&self.problems, &self.trouble) else {
            return;
        };
        let around = Around {
            props: props(trouble, self.program.is_some(), self.is_in_cells),
            ..self.around.clone()
        };
        let world = || (self.world)().alone();
        let Ok(mut over) = Preview::start(loaded.clone(), around, &world, now) else {
            // It was also told.
            return;
        };
        if self.program.is_some() {
            over.is_over_another();
        }
        if let Some(resize) = &self.resize {
            over.input(resize.clone());
        }
        if let Some(program) = &mut self.program {
            // Nothing happens there meanwhile.
            program.input(Input::WindowFocus(false));
            program.input(leave(now));
        }
        self.over = Some(over);
        self.is_new = true;
    }

    /// Takes away what lies over the program.
    fn uncover(&mut self) {
        if self.over.take().is_some() {
            self.is_new = true;
            if let Some(program) = &mut self.program {
                program.input(Input::WindowFocus(true));
            }
        }
    }

    /// Does what somebody wants who has seen what is wrong.
    fn hear(&mut self, now: f64) {
        let said = self.over.as_mut().map(Preview::heard).unwrap_or_default();
        for said in said {
            match said.as_str() {
                "hide" => self.uncover(),
                "fix" => self.orders.give(Order::Fix),
                "again" => {
                    self.uncover();
                    self.trouble = None;
                    if let Some(program) = &mut self.program {
                        // It has started before with the same.
                        let _ = program.again(&*self.world, now);
                    }
                    self.is_new = true;
                }
                _ => {}
            }
        }
    }

    /// Shows why the program has stopped, if it has just now.
    fn look_for_stop(&mut self, now: f64) {
        let stop = self.program.as_mut().and_then(Preview::new_stop);
        if let Some(trouble) = stop {
            self.trouble = Some(trouble);
            self.cover(now);
        }
    }

    /// What is on top, for which all is that a person does.
    fn top(&mut self) -> Option<&mut Preview> {
        self.over.as_mut().or(self.program.as_mut())
    }

    /// Something happened to the window. Gives whether that was something for the program.
    pub fn event(&mut self, event: Event, now: f64) -> bool {
        let is_used = match event {
            Event::Resized(metrics) => {
                self.input(crate::keys::resize(&metrics), now);
                true
            }
            event => self.top().is_some_and(|top| top.event(event)),
        };
        self.hear(now);
        self.look_for_stop(now);
        is_used
    }

    /// The same in the words of the scene. Gives whether something had a use for it.
    pub fn input(&mut self, input: Input, now: f64) -> bool {
        let is_used = if let Input::Resize { .. } = &input {
            self.resize = Some(input.clone());
            for one in self.program.iter_mut().chain(&mut self.over) {
                one.input(input.clone());
            }
            true
        } else {
            self.top().is_some_and(|top| top.input(input))
        };
        self.hear(now);
        self.look_for_stop(now);
        is_used
    }

    /// The person prefers something else now.
    pub fn set_look(&mut self, look: Look) {
        self.around.look = look;
        let all = self.program.iter_mut().chain(&mut self.over);
        all.for_each(|one| one.set_look(look));
        self.is_new = true;
    }

    /// What the program has asked for is there.
    pub fn answer(&mut self, id: OperationId, answer: Answer, now: f64) {
        if let Some(program) = &mut self.program {
            program.answer(id, answer);
        }
        self.look_for_stop(now);
    }

    /// Lets everything go on that has waited until now.
    pub fn pass(&mut self, now: f64) {
        let all = self.program.iter_mut().chain(&mut self.over);
        all.for_each(|one| one.pass(now));
        self.hear(now);
        self.look_for_stop(now);
    }

    /// Ends the program, as when its window is closed.
    pub fn end(&mut self) {
        self.over = None;
        if let Some(program) = &mut self.program {
            program.end();
        }
    }

    /// The window that the program wants, or one with this title if there is no program yet.
    pub fn window(&mut self, title: &str) -> WindowOptions {
        match self.program.as_mut() {
            Some(program) => program.window(),
            None => WindowOptions {
                title: title.to_owned(),
                ..WindowOptions::default()
            },
        }
    }

    /// What the program wants from the window since the last call.
    pub fn wishes(&mut self) -> Vec<Wish> {
        self.program
            .as_mut()
            .map(Preview::wishes)
            .unwrap_or_default()
    }

    /// What the scenes want from the window since the last call.
    pub fn asks(&mut self) -> Vec<Ask> {
        let Some(over) = &mut self.over else {
            return self.program.as_mut().map(Preview::asks).unwrap_or_default();
        };
        if let Some(program) = &mut self.program {
            // The pointer and the keyboard aren't there.
            program.asks();
        }
        over.asks()
    }

    /// When a frame is due without anything happening. A time long ago means with the next picture of the display.
    pub fn next(&mut self) -> Option<f64> {
        let all = self.program.iter_mut().chain(&mut self.over);
        all.filter_map(Preview::next).reduce(f64::min)
    }

    /// Makes the frame that will be seen at a time, and says what [`paint`](Self::paint) has to paint for it.
    pub fn frame(&mut self, time: f64) -> Frame {
        let mut frame = match (&mut self.program, &mut self.over) {
            (Some(one), None) | (None, Some(one)) => one.frame(time),
            (Some(program), Some(over)) => {
                let mut frame = program.frame(time);
                let above = over.frame(time);
                // What lies over the program doesn't move with it, so both are painted again.
                let moved = frame.moves.drain(..).chain(above.moves);
                let moved: Vec<IRect> = moved.map(|moved| moved.area).collect();
                frame.damage.extend(moved.into_iter().chain(above.damage));
                frame.next = [frame.next, above.next]
                    .into_iter()
                    .flatten()
                    .reduce(f64::min);
                frame
            }
            (None, None) => Frame::default(),
        };
        self.look_for_stop(time);
        if std::mem::take(&mut self.is_new)
            && let Some(one) = self.program.as_mut().or(self.over.as_mut())
        {
            frame.moves.clear();
            frame.damage = vec![one.bounds()];
        }
        frame
    }

    /// Paints a part of the last frame.
    pub fn paint(&mut self, painter: &mut dyn Painter, area: IRect) {
        let all = self.program.iter_mut().chain(&mut self.over);
        all.for_each(|one| one.paint(painter, area));
    }

    /// The scenes of the last frame, from the lowest to the highest, for a terminal.
    pub fn scenes(&mut self) -> Vec<&Scene> {
        let all = self.program.iter_mut().chain(&mut self.over);
        all.map(Preview::scene).collect()
    }

    /// The color behind everything, `0xRRGGBBAA`.
    pub fn surface(&mut self) -> Option<u32> {
        self.program.as_mut().or(self.over.as_mut())?.surface()
    }

    /// The terminal measures letters in another way than before.
    pub fn fonts_changed(&mut self) {
        let fonts = self.around.fonts.clone();
        let all = self.program.iter_mut().chain(&mut self.over);
        all.for_each(|one| one.set_fonts(fonts()));
    }
}

/// The pointer has gone.
fn leave(time: f64) -> Input {
    Input::Pointer {
        time,
        action: PointerAction::Leave,
        position: mosaic_scene::Point::new(-1.0, -1.0),
        kind: PointerKind::Mouse,
        id: 0,
        button: mosaic_scene::Button::Primary,
        pressure: 0.0,
        modifiers: mosaic_scene::Modifiers::default(),
    }
}

/// The properties of `Problems`.
fn props(trouble: &Trouble, behind: bool, cells: bool) -> Vec<(String, Json)> {
    let problem = |problem: &crate::source::Problem| {
        obj! { "text" => problem.text.as_str(), "place" => problem.place.as_str(), "code" => problem.code.as_str() }
    };
    let problems: Vec<Json> = trouble.problems.iter().map(problem).collect();
    let all = obj! {
        "problems" => problems,
        "others" => trouble.others,
        "stopped" => trouble.is_stop,
        "behind" => behind,
        "fixable" => trouble.fixable,
        "cells" => cells,
    };
    match all {
        Json::Obj(fields) => fields,
        _ => Vec::new(),
    }
}
