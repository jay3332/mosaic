//! What is in the windows or the terminal: the program, and over it what is wrong, until that is corrected.
//!
//! What is wrong lies over every window, and whoever puts it away in one does so in all. It is about the program and not about a window: with a
//! mistake, all of them show the last version that worked, and after a stop nothing goes on in any of them. Over one alone, the others would look
//! as if they were right, and nobody who writes in an editor sees which of them is in front.
//!
//! What is wrong is shown by a program too, `problems.mos`, on a scene of its own, so that it looks the same whatever theme the other has, also if there
//! is no other yet. It says what somebody wants by printing it. While it is there, all that a person does is for it.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::{Look, tools::Wrong};
use mosaic_paint::{IRect, Painter};
use mosaic_scene::{Ask, Frame, Input, NodeId, PointerAction, PointerKind, Scene, Size};
use mosaic_shell::{Event, Key, Modifiers, NamedKey, PointerPhase, WindowOptions};
use mosaic_tools::live::Trace;
use mosaic_tools::run::system::Wish;

use crate::live::Live;
use crate::preview::{Around, Preview};
use crate::source::{Loaded, News, Order, Orders};
use crate::trouble::Trouble;

/// The key with which a person closes the program to tools. It is only that while a tool is there.
fn ends_tools(key: &Key) -> bool {
    let Modifiers {
        shift,
        control,
        alt,
        meta,
    } = key.modifiers;
    key.pressed && key.named == NamedKey::Escape && shift && !control && !alt && !meta
}

/// A program with everything over it. All times are those of the caller's clock, in ms.
///
/// What a person does, what is painted and what a scene wants is about the window that [`use_window`](Self::use_window) says.
pub struct Shown {
    around: Around,
    program: Option<Preview>,
    /// What it was made from, for starting it again.
    last: Option<Loaded>,
    /// Its windows. There is always the first, also before there is a program.
    panes: Vec<Pane>,
    /// Which of them everything is about.
    at: usize,
    /// Windows were opened or closed, or the program is another one.
    has_other_windows: bool,
    /// What shows problems, once that is ready.
    problems: Option<Loaded>,
    /// What is wrong, also if somebody has put it away.
    trouble: Option<Trouble>,
    orders: Orders,
    /// In a terminal.
    is_in_cells: bool,
    /// Where tools come in.
    live: Option<Live>,
}

/// What belongs to one window.
#[derive(Default)]
struct Pane {
    /// Its number and its name in the program: see [`Preview::windows`].
    number: u32,
    name: String,
    /// What lies over it.
    over: Option<Preview>,
    /// How large it is, once somebody has said it.
    resize: Option<Input>,
    /// The next frame has nothing in common with the last one.
    is_new: bool,
    /// How long lines of code are in what lies over it.
    columns: usize,
    /// Something else is on top than when the window was told about its pointer and text field.
    has_turned: bool,
    /// The same for the assistive programs.
    is_another: bool,
    /// The keyboard is elsewhere.
    is_away: bool,
    /// Nobody can see it: it is minimized, or the program is in the background.
    is_hidden: bool,
    /// It fills the screen.
    is_full: bool,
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
            panes: vec![Pane::default()],
            at: 0,
            has_other_windows: true,
            problems: None,
            trouble: None,
            orders,
            is_in_cells,
            live,
        }
    }

    /// Whether there is anything to see.
    pub fn is_something(&self) -> bool {
        self.program.is_some() || self.pane().over.is_some()
    }

    fn pane(&self) -> &Pane {
        &self.panes[self.at]
    }

    /// Whether the window that everything is about now can be seen.
    pub fn can_be_seen(&self) -> bool {
        !self.pane().is_hidden
    }

    /// Whether the window that everything is about now has the keyboard.
    pub fn has_keyboard(&self) -> bool {
        !self.pane().is_away
    }

    /// Whether keys get to the commands of a view of the program in this window, wherever the keyboard is.
    pub fn hears_keys_at(&mut self, view: NodeId) -> bool {
        let mut program = self.program.iter_mut();
        program.all(|program| program.scene().hears_keys_at(view))
    }

    /// Whether one of its windows has it.
    pub fn is_in_front(&self) -> bool {
        self.panes.iter().any(|pane| !pane.is_away)
    }

    /// Whether the window that everything is about now fills the screen.
    pub fn is_full(&self) -> bool {
        self.pane().is_full
    }

    fn pane_mut(&mut self) -> &mut Pane {
        &mut self.panes[self.at]
    }

    /// The numbers of the windows that there have to be, each with a name that stays when the program is changed: see [`Preview::windows`].
    pub fn windows(&self) -> Vec<(u32, String)> {
        let panes = self.panes.iter();
        panes.map(|pane| (pane.number, pane.name.clone())).collect()
    }

    /// Whether there may be other windows than at the last call, or whether they may want something else.
    pub fn has_other_windows(&mut self) -> bool {
        self.is_something() && std::mem::take(&mut self.has_other_windows)
    }

    /// The window that everything is about from now on. False if there is none with this number.
    pub fn use_window(&mut self, number: u32) -> bool {
        let at = self.panes.iter().position(|pane| pane.number == number);
        at.map(|at| self.turn_to(at)).is_some()
    }

    fn turn_to(&mut self, at: usize) {
        self.at = at;
        if let Some(program) = &mut self.program {
            program.use_window(self.panes[at].number);
        }
    }

    /// Does something for each window.
    fn each(&mut self, mut work: impl FnMut(&mut Self)) {
        let before = self.at;
        for at in 0..self.panes.len() {
            self.turn_to(at);
            work(self);
        }
        self.turn_to(before);
    }

    /// Whether the window may be closed: see [`Preview::may_close`].
    pub fn may_close(&mut self, by_program: bool) -> bool {
        let number = self.pane().number;
        // What lies over the program is nothing that it could answer behind.
        self.pane().over.is_some()
            || (self.program.as_mut()).is_none_or(|program| program.may_close(number, by_program))
    }

    /// Closes the window. If it is the first one, the program ends.
    pub fn close(&mut self) {
        let number = self.pane().number;
        if number == 0 {
            return self.end();
        }
        if let Some(program) = &mut self.program {
            program.close(number);
        }
        self.panes.remove(self.at);
        self.has_other_windows = true;
        self.turn_to(0);
    }

    /// Gives a place here to each window of a program that is new or was changed. What is known about it stays.
    fn arrange(&mut self, now: f64) {
        let Some(program) = &self.program else {
            return;
        };
        let mut before = std::mem::take(&mut self.panes);
        for (number, name) in program.windows() {
            let at = before.iter().position(|pane| pane.name == name);
            let known = at.map(|at| before.swap_remove(at)).unwrap_or_default();
            self.panes.push(Pane {
                number,
                name,
                is_new: true,
                has_turned: true,
                is_another: true,
                ..known
            });
        }
        if self.panes.is_empty() {
            self.panes.push(Pane::default());
        }
        self.has_other_windows = true;
        self.at = 0;
        self.each(|shown| {
            let pane = shown.pane();
            let (resize, is_away) = (pane.resize.clone(), pane.is_away);
            let (is_hidden, is_full) = (pane.is_hidden, pane.is_full);
            let Some(program) = &mut shown.program else {
                return;
            };
            if let Some(resize) = resize {
                program.input(resize);
            }
            if is_away {
                program.input(Input::WindowFocus(false));
            }
            if is_hidden {
                program.input(Input::WindowShown(false));
            }
            if is_full {
                program.input(Input::WindowFull(true));
            }
        });
        if let (Some(live), Some(program)) = (&mut self.live, &mut self.program) {
            live.anew(program, now);
        }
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
                self.arrange(now);
                self.look_for_stop(now);
            }
            News::Trouble(trouble) => {
                self.trouble = Some(trouble);
                self.cover(now);
            }
            News::Looked => {
                if let Some(live) = &mut self.live {
                    live.looked();
                }
                self.serve(now);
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
        self.program = Some(Preview::start(loaded, self.around.clone(), now)?);
        Ok(())
    }

    /// Lays what is wrong over the program, in all windows.
    fn cover(&mut self, now: f64) {
        self.each(|shown| shown.cover_window(now));
    }

    fn cover_window(&mut self, now: f64) {
        let columns = self.columns_now();
        let (Some(loaded), Some(trouble)) = (&self.problems, &self.trouble) else {
            return;
        };
        let is_over_another = self.program.as_ref().is_some_and(Preview::has_content);
        let props = obj! {
            "problems" => trouble.words(columns),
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
        if let Some(resize) = &self.pane().resize {
            over.input(resize.clone());
        }
        if self.pane().is_away {
            over.input(Input::WindowFocus(false));
        }
        if let Some(program) = &mut self.program {
            // Nothing happens there meanwhile.
            program.input(Input::WindowFocus(false));
            program.input(leave(now));
        }
        let pane = self.pane_mut();
        (pane.over, pane.columns) = (Some(over), columns);
        (pane.is_new, pane.has_turned, pane.is_another) = (true, true, true);
    }

    /// How long lines of code are that fit into the window.
    fn columns_now(&self) -> usize {
        let width = match &self.pane().resize {
            Some(Input::Resize { size, .. }) => f64::from(size.width),
            _ => WIDEST,
        };
        let columns = match self.is_in_cells {
            true => (width - BESIDE_IN_CELLS) / LETTER_IN_CELLS,
            false => ((width - AROUND).min(WIDEST) - BESIDE) / LETTER,
        };
        columns.max(20.0) as usize
    }

    /// Takes away what lies over the program, in all windows.
    fn uncover(&mut self) {
        self.each(|shown| {
            let pane = shown.pane_mut();
            if pane.over.take().is_none() {
                return;
            }
            (pane.is_new, pane.has_turned, pane.is_another) = (true, true, true);
            let has_keyboard = !pane.is_away;
            if let Some(program) = &mut shown.program {
                program.input(Input::WindowFocus(has_keyboard));
            }
        });
    }

    /// Does what somebody wants who has seen what is wrong.
    fn hear(&mut self, now: f64) {
        let overs = self.panes.iter().filter_map(|pane| pane.over.as_ref());
        let said: Vec<String> = overs.flat_map(Preview::heard).collect();
        for said in said {
            match said.as_str() {
                "hide" => self.uncover(),
                "fix" => {
                    self.orders.give(Order::Fix);
                }
                "again" => {
                    self.uncover();
                    self.trouble = None;
                    if let Some(program) = &mut self.program {
                        program.end();
                    }
                    if let Some(last) = self.last.clone() {
                        // It has started before with the same.
                        let _ = self.begin(last, now);
                        self.arrange(now);
                    }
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
        let over = self.panes[self.at].over.as_mut();
        over.or(self.program.as_mut())
    }

    /// The program, and what lies over it in this window.
    fn both(&mut self) -> impl Iterator<Item = &mut Preview> {
        let over = &mut self.panes[self.at].over;
        self.program.iter_mut().chain(over)
    }

    /// The program, and all that lies over it.
    fn all(&mut self) -> impl Iterator<Item = &mut Preview> {
        let overs = self.panes.iter_mut().filter_map(|pane| pane.over.as_mut());
        self.program.iter_mut().chain(overs)
    }

    /// Somebody has put away why the program has stopped, and tries to use it all the same.
    fn remind(&mut self, is_use: bool, now: f64) {
        let is_stop = self.trouble.as_ref().is_some_and(|trouble| trouble.is_stop);
        if is_use && is_stop && self.pane().over.is_none() {
            self.cover(now);
        }
    }

    /// Something happened to the window. Gives whether that was something for the program.
    pub fn event(&mut self, event: Event, now: f64) -> bool {
        if let Event::Focus(on) = &event {
            if *on {
                // Only one window can have it.
                self.panes.iter_mut().for_each(|pane| pane.is_away = true);
            }
            self.pane_mut().is_away = !on;
        }
        let is_used = match event {
            Event::Resized(metrics) => {
                self.input(crate::keys::resize(&metrics), now);
                true
            }
            Event::State(state) => {
                self.input(Input::WindowShown(!state.hidden || state.covered), now);
                self.input(Input::WindowFull(state.fullscreen), now);
                false
            }
            Event::Key(key) if ends_tools(&key) && self.has_tool() => {
                if let Some(live) = &mut self.live {
                    live.end_by_person(self.program.as_mut());
                }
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
            self.pane_mut().resize = Some(input.clone());
            for one in self.both() {
                one.input(input.clone());
            }
            if self.pane().over.is_some() && self.pane().columns != self.columns_now() {
                self.cover_window(now);
            }
            true
        } else if let Input::WindowShown(on) | Input::WindowFull(on) = input {
            let pane = self.pane_mut();
            match input {
                Input::WindowShown(_) => pane.is_hidden = !on,
                _ => pane.is_full = on,
            }
            // Also for the program below something that lies over it.
            self.both().for_each(|one| _ = one.input(input.clone()));
            true
        } else {
            let is_press = matches!(
                input,
                Input::Pointer {
                    action: PointerAction::Down,
                    ..
                }
            );
            if let Input::WindowFocus(on) = &input {
                self.pane_mut().is_away = !on;
            }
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
        self.all().for_each(|one| one.set_look(look));
        let panes = self.panes.iter_mut();
        panes.for_each(|pane| pane.is_new = true);
    }

    /// What the program has asked for is there.
    pub fn answer(&mut self, id: OperationId, answer: Answer, now: f64) {
        if let Some(program) = &mut self.program {
            program.answer(id, answer);
        }
        self.look_for_stop(now);
    }

    /// Shows a place in the program.
    pub fn open_place(&mut self, address: &str, now: f64) {
        if let Some(program) = &mut self.program {
            program.open_place(address);
        }
        self.look_for_stop(now);
    }

    /// Lets everything go on that has waited until now.
    pub fn pass(&mut self, now: f64) {
        self.all().for_each(|one| one.pass(now));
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
            live.serve(
                self.program.as_mut(),
                self.trouble.as_ref(),
                &self.orders,
                now,
            );
            // What they did can have opened or closed a window, and they can have asked about another one.
            self.follow_windows();
            self.turn_to(self.at);
            self.look_for_stop(now);
        }
    }

    /// The size that a tool wants for the window with this number, once.
    pub fn wanted_size(&mut self) -> Option<(u32, Size)> {
        self.live.as_mut().and_then(Live::wanted_size)
    }

    /// What tools call this by.
    pub fn number(&self) -> Option<u32> {
        self.live.as_ref().map(Live::number)
    }

    /// Ends the program, as when its first window is closed.
    pub fn end(&mut self) {
        let panes = self.panes.iter_mut();
        panes.for_each(|pane| pane.over = None);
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
        let wishes = self.program.as_mut().map(Preview::wishes);
        self.follow_windows();
        wishes.unwrap_or_default()
    }

    /// Has a place here for each window that the program has opened by itself, and none for those that it or a tool has closed.
    fn follow_windows(&mut self) {
        let Some(open) = self.program.as_ref().map(Preview::windows) else {
            return;
        };
        let number = self.pane().number;
        let count = self.panes.len();
        self.panes.retain(|pane| {
            pane.number == 0 || open.iter().any(|(number, _)| *number == pane.number)
        });
        let mut has_changed = self.panes.len() != count;
        for (number, name) in open {
            if !self.panes.iter().any(|pane| pane.number == number) {
                self.panes.push(Pane {
                    number,
                    name,
                    is_new: true,
                    has_turned: true,
                    is_another: true,
                    ..Pane::default()
                });
                has_changed = true;
            }
        }
        if has_changed {
            let at = self.panes.iter().position(|pane| pane.number == number);
            self.at = at.unwrap_or(0);
            self.has_other_windows = true;
        }
    }

    /// What the scenes want from the window since the last call.
    pub fn asks(&mut self) -> Vec<Ask> {
        let of_program = self.program.as_mut().map(Preview::asks).unwrap_or_default();
        let new = match &mut self.panes[self.at].over {
            // The pointer and the keyboard aren't at the program.
            Some(over) => over.asks(),
            None => of_program,
        };
        let mut asks = Vec::new();
        if std::mem::take(&mut self.pane_mut().has_turned)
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
        std::mem::take(&mut self.pane_mut().is_another)
    }

    /// Whether the program has stopped.
    pub fn has_stopped(&self) -> bool {
        let session = self.program.as_ref().map(|program| &program.session);
        session.is_some_and(|session| session.stopped().is_some())
    }

    /// When a frame is due without anything happening. A time long ago means with the next picture of the display.
    pub fn next(&mut self) -> Option<f64> {
        if self.pane().is_new {
            return Some(f64::MIN);
        }
        let for_tools = self.live.as_ref().and_then(Live::next);
        let all = self.both().filter_map(Preview::next).chain(for_tools);
        all.reduce(f64::min)
    }

    /// Whether a tool uses the program, or has until a moment ago. The person has to see that, and can end it with Shift+Escape.
    pub fn has_tool(&self) -> bool {
        self.live.as_ref().is_some_and(Live::has_tool)
    }

    /// When a tool wants to know something, also if nothing is seen.
    pub fn next_for_tools(&self) -> Option<f64> {
        self.live.as_ref().and_then(Live::next_answer)
    }

    /// Makes the frame that will be seen at a time, and says what [`paint`](Self::paint) has to paint for it. Nothing if a tool has closed the
    /// window meanwhile. Then everything is about the first one.
    pub fn frame(&mut self, time: f64) -> Frame {
        let over = &mut self.panes[self.at].over;
        let mut frame = match (&mut self.program, over) {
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
        let number = self.pane().number;
        self.serve(time);
        if self.pane().number != number {
            return Frame::default();
        }
        if let Some(program) = &mut self.program {
            // What is painted is the program as it is after that.
            frame.damage.extend(program.changed_since());
        }
        if std::mem::take(&mut self.pane_mut().is_new)
            && let Some(one) = self.both().next()
        {
            frame.moves.clear();
            frame.damage = vec![one.bounds()];
        }
        frame
    }

    /// Paints a part of the last frame.
    pub fn paint(&mut self, painter: &mut dyn Painter, area: IRect) {
        self.both().for_each(|one| one.paint(painter, area));
    }

    /// Says how many ms the last frame took: the code with the places of all views, and painting.
    pub fn took(&mut self, code: f64, paint: f64, now: f64) {
        if let Some(live) = &mut self.live {
            live.frame_took(code, paint, now);
        }
    }

    /// The scenes of the last frame, from the lowest to the highest, for a terminal.
    pub fn scenes(&mut self) -> Vec<&Scene> {
        self.both().map(|one| &*one.scene()).collect()
    }

    /// The color behind everything, `0xRRGGBBAA`.
    pub fn surface(&mut self) -> Option<u32> {
        self.both().next()?.surface()
    }

    /// The terminal measures letters in another way than before.
    pub fn fonts_changed(&mut self) {
        let fonts = self.around.fonts.clone();
        self.both().for_each(|one| one.set_fonts(fonts()));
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
