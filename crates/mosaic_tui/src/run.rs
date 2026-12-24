//! Runs a program in a terminal.

use std::io::{self, Write};
use std::sync::mpsc::{Receiver, Sender, channel};

use mosaic_scene::{Input, Key, NamedKey, Point, PointerAction, PointerKind, Size, Str};

use crate::app::{App, Event, Notice, Options, RequestId, Shell, Target, Waker, Wish, now};
use crate::caps::Capabilities;
use crate::color::Depth;
use crate::input::{Item, Mouse, Parser, Reply, by_word, encode};
use crate::modes::{self, Modes};
use crate::screen::{CELL_HEIGHT, CELL_WIDTH, Screen};
use crate::sys::{self, Terminal, Woken};

/// Milliseconds from one frame to the next.
const FRAME: f64 = 1000.0 / 60.0;
/// The same through a connection, where every frame takes a part of it.
const FAR_FRAME: f64 = 1000.0 / 30.0;

/// How long to wait for the rest of something that starts with Escape, before it is the key: here, and far away.
const ESCAPE: f64 = 25.0;
const FAR_ESCAPE: f64 = 60.0;
/// The same for something long.
const STRING: f64 = 1000.0;

/// How long the first frame waits for the terminal to say what it can do.
const ANSWERS: f64 = 150.0;
const FAR_ANSWERS: f64 = 500.0;

/// How long a terminal may take to tell what is on the clipboard. Some ask the person first.
const CLIPBOARD: f64 = 3000.0;

/// How far the wheel scrolls with each step, in px.
const WHEEL: f32 = 48.0;

/// Two presses of Ctrl+C within this time always ask the program to close.
const TWICE: f64 = 1000.0;

/// Runs a program in the terminal until it ends.
///
/// If the output goes to a file or another program, the first frame is written as plain text, and that is all.
///
/// # Errors
/// When there is a terminal, but it can't be read or written. The program has ended then.
pub fn run(options: Options, mut app: impl App) -> io::Result<()> {
    now();
    let capabilities = Capabilities::guess(sys::var);
    let Some(capabilities) = capabilities.filter(|_| Terminal::is_there()) else {
        return print(&options, &mut app);
    };
    restore_after_panics();
    let terminal = Terminal::open()?;
    Runner::new(options, app, capabilities, terminal).run()
}

/// Panics are told after the terminal is as it was, so that they can be read.
fn restore_after_panics() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            sys::restore();
            before(info);
        }));
    });
}

fn resize_event((columns, rows): (i32, i32), least: (i32, i32)) -> Event {
    Event::Input(Input::Resize {
        size: Size::new(
            columns.max(least.0) as f32 * CELL_WIDTH,
            rows.max(least.1) as f32 * CELL_HEIGHT,
        ),
        scale: 1.0,
        insets: [0.0; 4],
    })
}

/// Writes the first frame as text.
fn print(options: &Options, app: &mut impl App) -> io::Result<()> {
    let capabilities = Capabilities {
        colors: Depth::None,
        joins: true,
        ..Capabilities::default()
    };
    let number = |name: &str| {
        sys::var(name)?
            .parse()
            .ok()
            .filter(|n| (1..10_000).contains(n))
    };
    let size = (
        number("COLUMNS").unwrap_or(80).max(options.least.0),
        number("LINES").unwrap_or(24).max(options.least.1),
    );
    let mut shell = Shell::new(capabilities.clone(), Waker(None));
    shell.size = size;
    let mut screen = Screen::new(capabilities, false);
    screen.resize(size.0, size.1);
    app.start(&mut shell);
    app.event(&mut shell, resize_event(size, options.least));
    let target = Target {
        screen: &mut screen,
        least: options.least,
        time: now(),
    };
    app.frame(&mut shell, target);
    let mut out = io::stdout().lock();
    let written = out
        .write_all(screen.plain_text().as_bytes())
        .and_then(|()| out.flush());
    match written {
        // Someone only wanted to see its first lines.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

struct Runner<A> {
    options: Options,
    app: A,
    shell: Shell,
    screen: Screen,
    terminal: Terminal,
    parser: Parser,
    /// What it reads and writes, kept for the next time.
    input: Vec<u8>,
    output: Vec<u8>,
    place: Modes,
    modes: Modes,
    is_far: bool,
    /// When the last bytes arrived, and the last frame was painted.
    read_at: f64,
    painted_at: f64,
    /// When Ctrl+C was pressed, if no other key was after it.
    interrupted_at: Option<f64>,
    /// Steps of the wheel that are not told yet.
    wheel: Option<(Input, Point)>,
    has_probes: bool,
    /// Requests for the clipboard that the terminal has not answered, and since when.
    asked: Vec<(RequestId, f64)>,
    pasted: (Sender<Pasted>, Receiver<Pasted>),
    /// What the program copied itself, if nobody else knows.
    copied: Option<String>,
    /// What came before the first frame.
    early: Vec<Item>,
}

type Pasted = (RequestId, Option<String>);

impl<A: App> Runner<A> {
    fn new(options: Options, app: A, capabilities: Capabilities, terminal: Terminal) -> Self {
        let waker = Waker(Some(terminal.waker()));
        let mut parser = Parser::new();
        parser.swaps_erase = terminal.swaps_erase();
        Self {
            place: Modes::place(&capabilities, &options),
            screen: Screen::new(capabilities.clone(), !options.full_screen),
            shell: Shell::new(capabilities, waker),
            options,
            app,
            terminal,
            parser,
            input: Vec::new(),
            output: Vec::new(),
            modes: Modes::default(),
            is_far: !sys::is_here(),
            read_at: 0.0,
            painted_at: f64::NEG_INFINITY,
            interrupted_at: None,
            wheel: None,
            has_probes: false,
            asked: Vec::new(),
            pasted: channel(),
            copied: None,
            early: Vec::new(),
        }
    }

    fn run(mut self) -> io::Result<()> {
        let result = self.live();
        // Whatever happened, the terminal gets its own back.
        self.screen.leave(&mut self.output);
        let written = self.terminal.write(&self.output);
        self.terminal.set_cleanup(&self.cleanup(false));
        sys::restore();
        if let Some(signal) = result? {
            self.terminal.die(signal);
        }
        written
    }

    /// What brings the terminal back. After a crash the cursor may be anywhere.
    fn cleanup(&self, crashed: bool) -> Vec<u8> {
        let mut out = Vec::new();
        if crashed {
            // Ends a string that was being sent.
            out.extend_from_slice(b"\x1b\\");
        }
        out.extend_from_slice(&self.modes.off);
        out.extend_from_slice(&self.place.off);
        if crashed && !self.options.full_screen {
            out.extend_from_slice(b"\r\n\x1b[J");
        }
        out
    }

    /// Takes over the terminal.
    fn enter(&mut self) -> io::Result<()> {
        let mut on = self.place.on.clone();
        on.extend_from_slice(&self.modes.on);
        self.terminal.enter(&on, &self.cleanup(true))
    }

    /// Until the program ends. Returns the signal if it was one.
    fn live(&mut self) -> io::Result<Option<i32>> {
        self.enter()?;
        if let Some(signal) = self.ask()? {
            return Ok(Some(signal));
        }
        self.app.start(&mut self.shell);
        self.resize();
        for item in std::mem::take(&mut self.early) {
            self.take(item);
        }
        loop {
            if self.terminal.is_restored() {
                // The program survived a panic.
                self.enter()?;
                self.screen.forget();
                self.shell.request_frame();
            }
            self.do_wishes()?;
            let wait = self.paint()?;
            if self.shell.quits {
                return Ok(None);
            }
            let woken = self.terminal.wait(wait)?;
            if let Some(signal) = self.handle(woken)? {
                return Ok(Some(signal));
            }
        }
    }

    /// Asks the terminal what it can do, and waits a little for the answers.
    fn ask(&mut self) -> io::Result<Option<i32>> {
        let size = self.terminal.size();
        let mut capabilities = self.shell.capabilities.clone();
        capabilities.cell = size.cell;
        if capabilities.can_be_asked || capabilities.has_colors {
            self.has_probes = self.options.full_screen && capabilities.can_be_asked;
            if self.has_probes {
                self.parser.awaits_positions = 2;
            }
            self.terminal.write(&match capabilities.can_be_asked {
                true => modes::questions(self.has_probes),
                false => [modes::COLORS, b"\x1b[c"].concat(),
            })?;
            let end = now() + if self.is_far { FAR_ANSWERS } else { ANSWERS };
            loop {
                let left = end - now();
                if left <= 0.0 {
                    break;
                }
                let woken = self.terminal.wait(Some(left))?;
                if woken.ended.is_some() {
                    return Ok(woken.ended);
                }
                if woken.input && !self.read()? {
                    return Ok(Some(HANG_UP));
                }
                let mut is_done = false;
                while let Some(item) = self.parser.next() {
                    match item {
                        Item::Reply(reply) => {
                            is_done |= matches!(reply, Reply::Attributes(_));
                            self.learn(&mut capabilities, &reply);
                        }
                        // Typed before the program was ready.
                        item => self.early.push(item),
                    }
                }
                if is_done {
                    break;
                }
            }
        }
        self.adopt(capabilities)?;
        Ok(None)
    }

    /// Takes in an answer. Whether it changed something.
    fn learn(&mut self, capabilities: &mut Capabilities, reply: &Reply) -> bool {
        match reply {
            Reply::Position { column, .. } if self.has_probes => {
                // The first answer is about `-` and three more, the second one about a woman in space.
                let is_first = self.parser.awaits_positions == 1;
                let before = (capabilities.repeats, capabilities.joins);
                match is_first {
                    true => capabilities.repeats = *column == 5,
                    false => capabilities.joins |= *column == 3,
                }
                before != (capabilities.repeats, capabilities.joins)
            }
            Reply::Attributes(_) => {
                // Nothing that was asked before is answered anymore.
                self.parser.awaits_positions = 0;
                capabilities.learn(reply)
            }
            _ => capabilities.learn(reply),
        }
    }

    /// Makes use of what is known now.
    fn adopt(&mut self, capabilities: Capabilities) -> io::Result<()> {
        let modes = Modes::new(&capabilities, &self.options);
        if modes != self.modes {
            let mut out = std::mem::replace(&mut self.modes, modes).off;
            out.extend_from_slice(&self.modes.on);
            self.terminal.set_cleanup(&self.cleanup(true));
            self.terminal.write(&out)?;
        }
        if capabilities != *self.screen.capabilities() {
            self.screen.set_capabilities(capabilities.clone());
            self.shell.request_frame();
        }
        self.parser.modern_keys = capabilities.modern_keys;
        self.shell.set_capabilities(capabilities);
        Ok(())
    }

    /// Reads what there is. False if the terminal is gone.
    fn read(&mut self) -> io::Result<bool> {
        self.input.clear();
        let is_there = self.terminal.read(&mut self.input)?;
        self.parser.feed(&self.input);
        self.read_at = now();
        Ok(is_there)
    }

    /// Asks for the size, and tells it.
    fn resize(&mut self) {
        let size = self.terminal.size();
        let cells = (size.columns.clamp(1, 1000), size.rows.clamp(1, 1000));
        if let (Some(cell), true) = (size.cell, size.cell != self.shell.capabilities.cell) {
            self.shell.capabilities.cell = Some(cell);
            self.screen
                .set_capabilities(self.shell.capabilities.clone());
            self.shell.request_frame();
        }
        if self.shell.size == cells {
            return;
        }
        self.shell.size = cells;
        self.screen.resize(cells.0, cells.1);
        self.shell.request_frame();
        self.app
            .event(&mut self.shell, resize_event(cells, self.options.least));
    }

    /// Paints if it is time for it. Returns how long to wait for what comes next.
    fn paint(&mut self) -> io::Result<Option<f64>> {
        let time = now();
        let frame = if self.is_far { FAR_FRAME } else { FRAME };
        let next = self.painted_at + frame;
        // The last frame is always painted, as it may stay.
        if self.shell.wants_frame && (time >= next || self.shell.quits) {
            self.painted_at = time;
            self.shell.wants_frame = false;
            let target = Target {
                screen: &mut self.screen,
                least: self.options.least,
                time,
            };
            self.app.frame(&mut self.shell, target);
        }
        self.screen.set_cursor(self.shell.caret);
        self.screen.flush(&mut self.output);
        if !self.output.is_empty() {
            self.terminal.write(&self.output)?;
            self.output.clear();
        }
        let times = [
            self.shell.wants_frame.then_some(self.painted_at + frame),
            self.shell.wake_at,
            self.parser
                .is_waiting()
                .then(|| self.read_at + self.patience()),
            self.asked.first().map(|(_, since)| since + CLIPBOARD),
        ];
        let first = times.into_iter().flatten().reduce(f64::min);
        Ok(match self.shell.wishes.is_empty() {
            true => first.map(|time| (time - now()).max(0.0)),
            false => Some(0.0),
        })
    }

    /// How long to wait for the rest of a sequence.
    fn patience(&self) -> f64 {
        match self.parser.is_in_string() {
            true => STRING,
            false if self.is_far => FAR_ESCAPE,
            false => ESCAPE,
        }
    }

    fn handle(&mut self, woken: Woken) -> io::Result<Option<i32>> {
        if woken.ended.is_some() {
            self.app.notice(&mut self.shell, Notice::Suspended);
            return Ok(woken.ended);
        }
        if woken.suspend {
            self.suspend()?;
        } else if woken.resumed {
            // It was stopped without a chance to clean up, and something else used the terminal. What the terminal keeps for the end must
            // not be there twice.
            self.terminal.write(&self.cleanup(false))?;
            self.enter()?;
            self.screen.forget();
        }
        if woken.resized || woken.resumed {
            self.resize();
        }
        if woken.input {
            if !self.read()? {
                self.app.notice(&mut self.shell, Notice::Suspended);
                return Ok(Some(HANG_UP));
            }
            while let Some(item) = self.parser.next() {
                self.take(item);
            }
        }
        if self.parser.is_waiting() && now() >= self.read_at + self.patience() {
            if let Some(item) = self.parser.give_up() {
                self.take(item);
            }
            while let Some(item) = self.parser.next() {
                self.take(item);
            }
        }
        self.tell_wheel();
        while let Ok((id, text)) = self.pasted.1.try_recv() {
            self.pasted(id, text);
        }
        while let Some(&(id, since)) = self.asked.first()
            && now() >= since + CLIPBOARD
        {
            self.asked.remove(0);
            self.pasted(id, None);
        }
        let is_time = self.shell.wake_at.is_some_and(|time| now() >= time);
        if woken.woken || is_time {
            if is_time {
                self.shell.wake_at = None;
            }
            self.app.wake(&mut self.shell);
        }
        Ok(None)
    }

    fn send(&mut self, input: Input) -> bool {
        self.app.event(&mut self.shell, Event::Input(input))
    }

    fn take(&mut self, item: Item) {
        if !matches!(item, Item::Mouse(Mouse::Wheel { .. })) {
            self.tell_wheel();
        }
        match item {
            Item::Key(key) => self.press(key),
            // The scene doesn't care, and few terminals tell.
            Item::Released(_) => {}
            Item::Mouse(mouse) => self.point(mouse),
            Item::Focus(on) => {
                self.send(Input::WindowFocus(on));
            }
            Item::Paste(text) => {
                self.send(Input::Paste(text.as_str().into()));
            }
            Item::Reply(reply) => self.answer(&reply),
        }
    }

    fn press(&mut self, key: Key) {
        let time = now();
        let held = key.modifiers;
        let shortcut = match held.control && !held.alt && !held.meta && !held.shift {
            true => key.text.chars().next(),
            false => None,
        };
        let is_second =
            shortcut == Some('c') && self.interrupted_at.is_some_and(|at| time < at + TWICE);
        self.interrupted_at = (shortcut == Some('c') && !is_second).then_some(time);
        // What it would type, if nothing else happens.
        let types = !key.text.is_empty() && !held.control && !held.meta && !held.alt;
        let text: Option<Str> = types.then(|| key.text.clone());
        let was_used = if key.named == NamedKey::Character && key.text.chars().nth(1).is_some() {
            // Text of an input method, not a key.
            false
        } else {
            let by_word = by_word(&key);
            // Only if the program has nothing else for Alt.
            self.send(Input::Key { time, key })
                || by_word.is_some_and(|key| self.send(Input::Key { time, key }))
        };
        if is_second || !was_used && shortcut == Some('c') {
            self.app.event(&mut self.shell, Event::CloseRequested);
        } else if was_used {
            // Nothing else has to happen.
        } else if let Some(text) = text {
            self.send(Input::Text(text));
        } else if shortcut == Some('z') && cfg!(unix) {
            self.shell.suspend();
        } else if shortcut == Some('l') {
            self.screen.forget();
        }
    }

    /// Where something in the terminal is, in px.
    fn position(&self, x: i32, y: i32) -> Point {
        let (width, height) = match self.shell.capabilities.cell {
            Some(cell) if self.shell.capabilities.fine_mouse => cell,
            // The left part of a cell, so that a click puts the caret before a letter.
            _ => {
                let at = |n: i32, part: f32| n as f32 + part;
                return Point::new(at(x, 0.4) * CELL_WIDTH, at(y, 0.5) * CELL_HEIGHT);
            }
        };
        let at = |n: i32, size: u32, px: f32| (n as f32 + 0.5) * px / size as f32;
        Point::new(at(x, width, CELL_WIDTH), at(y, height, CELL_HEIGHT))
    }

    fn point(&mut self, mouse: Mouse) {
        let time = now();
        match mouse {
            Mouse::Pointer {
                action,
                button,
                x,
                y,
                modifiers,
                ..
            } => {
                let position = self.position(x, y);
                let used = self.send(Input::Pointer {
                    time,
                    action,
                    position,
                    kind: PointerKind::Mouse,
                    id: 0,
                    button,
                    pressure: 0.5,
                    modifiers,
                });
                if used && action == PointerAction::Down {
                    self.interrupted_at = None;
                }
            }
            Mouse::Wheel {
                right,
                down,
                x,
                y,
                modifiers,
            } => {
                let step = Point::new(right as f32 * WHEEL, down as f32 * WHEEL);
                let at = self.position(x, y);
                match &mut self.wheel {
                    // Many steps can arrive at once.
                    Some((
                        Input::Wheel {
                            position,
                            delta,
                            modifiers: held,
                            ..
                        },
                        _,
                    )) if *position == at && *held == modifiers => {
                        (delta.x, delta.y) = (delta.x + step.x, delta.y + step.y);
                    }
                    _ => {
                        self.tell_wheel();
                        let input = Input::Wheel {
                            time,
                            position: at,
                            delta: step,
                            precise: false,
                            modifiers,
                        };
                        self.wheel = Some((input, at));
                    }
                }
            }
        }
    }

    /// Tells the steps of the wheel that came together.
    fn tell_wheel(&mut self) {
        if let Some((input, _)) = self.wheel.take() {
            self.send(input);
        }
    }

    /// An answer to a question, or news.
    fn answer(&mut self, reply: &Reply) {
        match reply {
            Reply::Clipboard(text) => {
                if !self.asked.is_empty() {
                    let (id, _) = self.asked.remove(0);
                    self.pasted(id, Some(text.clone()));
                }
            }
            Reply::Dark(_) => self.shell.wishes.push(Wish::AskColors),
            reply => {
                let mut capabilities = self.shell.capabilities.clone();
                if !self.learn(&mut capabilities, reply) {
                    return;
                }
                let has_fonts = capabilities.joins != self.shell.capabilities.joins;
                let before = self.shell.appearance.clone();
                // A terminal that can't be written to is noticed soon enough.
                let _ = self.adopt(capabilities);
                if has_fonts {
                    self.app.notice(&mut self.shell, Notice::Fonts);
                }
                if self.shell.appearance != before {
                    self.app.notice(&mut self.shell, Notice::Appearance);
                }
            }
        }
    }

    fn pasted(&mut self, id: RequestId, text: Option<String>) {
        let text = text.or_else(|| self.copied.clone());
        self.app
            .notice(&mut self.shell, Notice::Clipboard(id, text));
    }

    /// Does what the program wants from the terminal.
    fn do_wishes(&mut self) -> io::Result<()> {
        for wish in std::mem::take(&mut self.shell.wishes) {
            let can_talk = !self.shell.capabilities.is_basic;
            match wish {
                Wish::Title(title) => {
                    if can_talk {
                        if self.options.title.is_empty() {
                            // It has to come back at the end.
                            self.options.title.clone_from(&title);
                            self.place = Modes::place(&self.shell.capabilities, &self.options);
                            self.terminal.set_cleanup(&self.cleanup(true));
                            self.output.extend_from_slice(b"\x1b[22;2t");
                        }
                        self.options.title.clone_from(&title);
                        self.output.extend_from_slice(&modes::title(&title));
                    }
                }
                Wish::Bell => self.output.push(7),
                Wish::AskColors => self.output.extend_from_slice(modes::COLORS),
                Wish::Copy(text) => {
                    sys::write_clipboard(&text);
                    if can_talk && cfg!(unix) {
                        self.output.extend_from_slice(b"\x1b]52;c;");
                        encode(text.as_bytes(), &mut self.output);
                        self.output.extend_from_slice(b"\x1b\\");
                    }
                    self.copied = Some(text);
                }
                Wish::ReadClipboard(id) => {
                    let (sender, waker) = (self.pasted.0.clone(), self.shell.waker());
                    let is_read = sys::read_clipboard(move |text| {
                        // Nobody waits for it if the program has ended.
                        let _ = sender.send((id, text));
                        waker.wake();
                    });
                    if !is_read {
                        if self.shell.capabilities.can_be_asked {
                            self.output.extend_from_slice(modes::CLIPBOARD);
                            self.asked.push((id, now()));
                        } else {
                            self.pasted(id, None);
                        }
                    }
                }
                Wish::Suspend => self.suspend()?,
            }
        }
        Ok(())
    }

    /// Gives the terminal back until the shell continues the program.
    fn suspend(&mut self) -> io::Result<()> {
        self.app.notice(&mut self.shell, Notice::Suspended);
        self.screen.leave(&mut self.output);
        self.terminal.write(&self.output)?;
        self.output.clear();
        self.terminal.set_cleanup(&self.cleanup(false));
        sys::restore();
        self.terminal.stop();
        self.enter()?;
        self.screen.restart();
        // It may be different now, and has to be told in any case.
        self.shell.size = (0, 0);
        self.resize();
        self.shell.request_frame();
        self.app.notice(&mut self.shell, Notice::Resumed);
        // Its colors as well.
        if self.shell.capabilities.can_be_asked || self.shell.capabilities.has_colors {
            self.output.extend_from_slice(modes::COLORS);
        }
        Ok(())
    }
}

/// What a program gets when its terminal is closed.
const HANG_UP: i32 = 1;
