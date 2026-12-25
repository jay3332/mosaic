//! What is in the window or the terminal: the program, and over it what is wrong, until that is corrected.
//!
//! What is wrong is shown by a program too, `problems.mos`, on a scene of its own, so that it looks the same whatever theme the other has, also if there
//! is no other yet. It says what somebody wants by printing it. While it is there, all that a person does is for it.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::{Look, tools::Wrong};
use mosaic_paint::{IRect, Painter};
use mosaic_scene::{Ask, Frame, Input, PointerAction, PointerKind, Scene, Size};
use mosaic_shell::{Event, PointerPhase, WindowOptions};
use mosaic_tools::live::Trace;
use mosaic_tools::run::system::Wish;

use crate::live::Live;
use crate::preview::{Around, Preview};
use crate::source::{Loaded, News, Order, Orders};
use crate::trouble::Trouble;

/// A program with everything over it. All times are those of the caller's clock, in ms.
pub struct Shown {
    around: Around,
    program: Option<Preview>,
    /// What it was made from, for starting it again.
    last: Option<Loaded>,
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
    /// How long lines of code are in what lies over the program.
    columns: usize,
    /// Something else is on top than when the window was told about its pointer and text field.
    has_turned: bool,
    /// The same for the assistive programs.
    has_another_on_top: bool,
    /// Where tools come in.
    live: Option<Live>,
}

impl Shown {
    pub fn new(around: Around, orders: Orders, is_in_cells: bool, live: Option<Live>) -> Self {
        let trace = live.as_ref().map(|live| live.trace.clone());
        let around = Around {
            trace: trace.unwrap_or_default(),
            ..around
        };
        Self {
            around,
            program: None,
            last: None,
            over: None,
            problems: None,
            trouble: None,
            resize: None,
            is_new: true,
            orders,
            is_in_cells,
            columns: 0,
            has_turned: false,
            has_another_on_top: true,
            live,
        }
    }

    /// Whether there is anything to see.
    pub fn is_something(&self) -> bool {
        self.program.is_some() || self.over.is_some()
    }

    /// Whether there is a program.
    pub fn is_program(&self) -> bool {
        self.program.is_some()
    }

    /// Something has come of the files. This fails if the program can't be shown at all.
    pub fn news(&mut self, news: News, now: f64) -> Result<(), Wrong> {
        match news {
            News::Program(loaded) => {
                self.trouble = None;
                self.uncover();
                self.last = Some(Loaded::clone(&loaded));
                match &mut self.program {
                    Some(program) => program.load(*loaded, now)?,
                    None => self.begin(*loaded, now)?,
                }
                self.is_another();
                self.is_new = true;
                self.has_turned = true;
                self.has_another_on_top = true;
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

    /// Starts a program from its beginning.
    fn begin(&mut self, loaded: Loaded, now: f64) -> Result<(), Wrong> {
        let mut program = Preview::start(loaded, self.around.clone(), now)?;
        if let Some(resize) = &self.resize {
            program.input(resize.clone());
        }
        self.program = Some(program);
        Ok(())
    }

    /// Lays what is wrong over the program.
    fn cover(&mut self, now: f64) {
        let (Some(loaded), Some(trouble)) = (&self.problems, &self.trouble) else {
            return;
        };
        let is_over_another = self.program.is_some();
        self.columns = self.columns_now();
        let props = obj! {
            "problems" => trouble.words(self.columns),
            "others" => trouble.others,
            "stopped" => trouble.is_stop,
            "behind" => is_over_another,
            "fixable" => trouble.fixable,
            "cells" => self.is_in_cells,
        };
        let around = Around {
            props: match props {
                Json::Obj(fields) => fields,
                _ => Vec::new(),
            },
            dog: None,
            trace: Trace::default(),
            ..self.around.clone()
        };
        let Ok(mut over) = Preview::start(loaded.clone(), around, now) else {
            // It was also told.
            return;
        };
        if is_over_another {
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
        self.has_turned = true;
        self.has_another_on_top = true;
    }

    /// How long lines of code are that fit into the window.
    fn columns_now(&self) -> usize {
        let width = match &self.resize {
            Some(Input::Resize { size, .. }) => f64::from(size.width),
            _ => WIDEST,
        };
        let columns = match self.is_in_cells {
            true => (width - BESIDE_IN_CELLS) / LETTER_IN_CELLS,
            false => ((width - AROUND).min(WIDEST) - BESIDE) / LETTER,
        };
        columns.max(20.0) as usize
    }

    /// Takes away what lies over the program.
    fn uncover(&mut self) {
        if self.over.take().is_some() {
            self.is_new = true;
            self.has_turned = true;
            self.has_another_on_top = true;
            if let Some(program) = &mut self.program {
                program.input(Input::WindowFocus(true));
            }
        }
    }

    /// Does what somebody wants who has seen what is wrong.
    fn hear(&mut self, now: f64) {
        let said = self.over.as_ref().map(Preview::heard).unwrap_or_default();
        for said in said {
            match said.as_str() {
                "hide" => self.uncover(),
                "fix" => self.orders.give(Order::Fix),
                "again" => {
                    self.uncover();
                    self.trouble = None;
                    if let Some(program) = &mut self.program {
                        program.end();
                    }
                    if let Some(last) = self.last.clone() {
                        // It has started before with the same.
                        let _ = self.begin(last, now);
                        self.is_another();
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
    pub fn top(&mut self) -> Option<&mut Preview> {
        self.over.as_mut().or(self.program.as_mut())
    }

    /// Somebody has put away why the program has stopped, and tries to use it all the same.
    fn remind(&mut self, is_use: bool, now: f64) {
        let is_stop = self.trouble.as_ref().is_some_and(|trouble| trouble.is_stop);
        if is_use && is_stop && self.over.is_none() {
            self.cover(now);
        }
    }

    /// Something happened to the window. Gives whether that was something for the program.
    pub fn event(&mut self, event: Event, now: f64) -> bool {
        let is_used = match event {
            Event::Resized(metrics) => {
                self.input(crate::keys::resize(&metrics), now);
                true
            }
            event => {
                let is_press = matches!(&event, Event::Pointer(pointer) if pointer.phase == PointerPhase::Down);
                self.remind(is_press || matches!(event, Event::Key(_)), now);
                self.top().is_some_and(|top| top.event(event))
            }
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
            if self.over.is_some() && self.columns != self.columns_now() {
                self.cover(now);
            }
            true
        } else {
            let is_press = matches!(
                input,
                Input::Pointer {
                    action: PointerAction::Down,
                    ..
                }
            );
            self.remind(is_press || matches!(input, Input::Key { .. }), now);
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
        self.serve(now);
    }

    /// Does what tools want, and answers them.
    fn serve(&mut self, now: f64) {
        let Some(live) = &mut self.live else {
            return;
        };
        // As long as nothing has come of the files, tools wait for it like everybody.
        if self.program.is_some() || self.trouble.is_some() {
            live.serve(self.program.as_mut(), self.trouble.as_ref(), now);
            self.look_for_stop(now);
        }
    }

    /// The program is another one than before, also if it is only a new version. Tools have to know that.
    fn is_another(&mut self) {
        if let (Some(live), Some(program)) = (&mut self.live, &mut self.program) {
            live.anew(program);
        }
    }

    /// The size that a tool wants for the window, once.
    pub fn wanted_size(&mut self) -> Option<Size> {
        self.live.as_mut().and_then(Live::wanted_size)
    }

    /// What tools call this by.
    pub fn number(&self) -> Option<u32> {
        self.live.as_ref().map(Live::number)
    }

    /// Ends the program, as when its window is closed.
    pub fn end(&mut self) {
        self.over = None;
        if let Some(program) = &mut self.program {
            program.end();
        }
    }

    /// The window that the program wants. Without a title of its own, and before there is a program, it gets this one.
    pub fn window(&mut self, title: &str) -> WindowOptions {
        let program = self.program.as_mut();
        let mut options = program.map(Preview::window).unwrap_or_default();
        if options.title.is_empty() {
            title.clone_into(&mut options.title);
        }
        options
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
        let of_program = self.program.as_mut().map(Preview::asks).unwrap_or_default();
        let new = match &mut self.over {
            // The pointer and the keyboard aren't at the program.
            Some(over) => over.asks(),
            None => of_program,
        };
        let mut asks = Vec::new();
        if std::mem::take(&mut self.has_turned)
            && let Some(top) = self.top()
        {
            let (cursor, field) = top.pointed();
            asks.extend([Ask::Cursor(cursor), Ask::TextInput(field)]);
        }
        asks.extend(new);
        asks
    }

    /// Whether something else is on top than at the last call.
    pub fn has_another_on_top(&mut self) -> bool {
        std::mem::take(&mut self.has_another_on_top)
    }

    /// Whether the program has stopped.
    pub fn has_stopped(&self) -> bool {
        let session = self.program.as_ref().map(|program| &program.session);
        session.is_some_and(|session| session.stopped().is_some())
    }

    /// When a frame is due without anything happening. A time long ago means with the next picture of the display.
    pub fn next(&mut self) -> Option<f64> {
        let all = self.program.iter_mut().chain(&mut self.over);
        let for_tools = self.live.as_ref().and_then(Live::next);
        let all = all.filter_map(Preview::next).chain(for_tools);
        all.reduce(f64::min)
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
        self.serve(time);
        if let Some(program) = &mut self.program {
            // What is painted is the program as it is after that.
            frame.damage.extend(program.changed_since());
        }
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
        all.map(|one| &*one.scene()).collect()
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

/// The size of a letter of code in `problems.mos`, and what is beside a line of code there: in a window, and in a terminal.
const LETTER: f64 = 7.8;
const BESIDE: f64 = 66.0;
const LETTER_IN_CELLS: f64 = 8.0;
const BESIDE_IN_CELLS: f64 = 80.0;
/// How wide `problems.mos` is at the most, and its distance from the edges of the window.
const WIDEST: f64 = 760.0;
const AROUND: f64 = 32.0;

#[cfg(test)]
mod tests;
