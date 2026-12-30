//! Shows what a command is doing while it does it, and at the end how long that took.
//!
//! What is done says [`mosaic_base::progress`]. Here a thread looks at it ten times in a second and writes some lines on standard error, each time
//! over the last ones. The terminal stays as it is: the cursor is always visible and at the start of the line below, so Ctrl+C, a panic or a
//! killed process leave nothing that somebody has to clean up.

#[cfg(test)]
mod tests;

use std::env;
use std::io::{self, IsTerminal, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mosaic_base::progress::{Following, Part, Progress, State, Taken, What};
use mosaic_tools::style::{self, Style, printable, width};

/// What ends before this shows nothing, so that nothing flickers.
const PATIENCE: Duration = Duration::from_millis(300);
/// From one picture to the next. Times have one digit after the point, so more would show nothing new.
const EACH: Duration = Duration::from_millis(100);
/// Without a terminal, a step has to take this long before anybody hears of it, and then this long until the next line.
const LONG: Duration = Duration::from_secs(5);
const NEXT_LINE: Duration = Duration::from_secs(20);
/// Cells of a bar.
const BAR: usize = 16;
/// A line is never wider, so that nobody has to look for its end.
const WIDEST: usize = 100;
/// Steps that take less aren't worth a word. They would have the time 0.00 s.
const SHORTEST: Duration = Duration::from_millis(5);

/// What is on the screen now, for a panic, which has to write below it.
static SCREEN: Mutex<Option<Arc<Screen>>> = Mutex::new(None);

/// Shows the steps of this thread until it is dropped.
#[derive(Debug)]
pub struct Shown {
    _following: Following,
    screen: Arc<Screen>,
    ticker: Option<(Sender<()>, JoinHandle<()>)>,
}

impl Shown {
    /// Begins, if standard error is a terminal where lines can be written again.
    pub fn begin(style: Style) -> Option<Self> {
        style::room()?;
        Some(Self::with(style, tick))
    }

    /// The same where nothing can be written again, such as in a file: now and then there is a line, if it takes long.
    pub fn begin_in_lines(style: Style) -> Self {
        Self::with(style, tick_in_lines)
    }

    fn with(style: Style, tick: fn(&Progress, &Screen, &Receiver<()>)) -> Self {
        let progress = Progress::new();
        let screen = Arc::new(Screen {
            style,
            // The others break lines that don't fit any more, so they take more rows than before.
            cuts: ["XTERM_VERSION", "STY"]
                .iter()
                .any(|name| env::var_os(name).is_some()),
            drawn: Mutex::default(),
        });
        let teller = screen.clone();
        progress.on_say(move |text| teller.say(text));
        let _following = progress.follow();
        let (stop, wait) = channel();
        let of_thread = screen.clone();
        let thread = thread::Builder::new().name("progress".into());
        let ticker = thread.spawn(move || tick(&progress, &of_thread, &wait));
        *lock(&SCREEN) = Some(screen.clone());
        Self {
            _following,
            screen,
            // Without a thread there is only nothing to see.
            ticker: ticker.ok().map(|thread| (stop, thread)),
        }
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some((stop, thread)) = self.ticker.take() {
            drop(stop);
            let _ = thread.join();
        }
        self.screen.end(&mut lock(&self.screen.drawn));
        *lock(&SCREEN) = None;
    }
}

/// Takes away what is on the screen, and lets nothing come after it. A panic calls this, so it waits for nobody.
pub fn clear() {
    let screen = match SCREEN.try_lock() {
        Ok(screen) => screen.clone(),
        Err(_) => None,
    };
    let Some(screen) = screen else { return };
    match screen.drawn.try_lock() {
        Ok(mut drawn) => screen.end(&mut drawn),
        Err(TryLockError::Poisoned(drawn)) => screen.end(&mut drawn.into_inner()),
        Err(TryLockError::WouldBlock) => {}
    };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tick(progress: &Progress, screen: &Screen, wait: &Receiver<()>) {
    let mut patience = PATIENCE;
    while wait.recv_timeout(patience) == Err(RecvTimeoutError::Timeout) {
        patience = EACH;
        if let Some(room) = style::room() {
            screen.draw(&live(&progress.parts(), room, screen.style), room.0);
        }
    }
}

fn tick_in_lines(progress: &Progress, screen: &Screen, wait: &Receiver<()>) {
    let mut patience = LONG;
    while wait.recv_timeout(patience) == Err(RecvTimeoutError::Timeout) {
        patience = NEXT_LINE;
        if let Some(line) = in_a_line(&progress.parts()) {
            screen.say(&line);
        }
    }
}

/// What is being done now, as one sentence. Nothing between two steps.
fn in_a_line(parts: &[Part]) -> Option<String> {
    let mut rows = parts.iter().flat_map(rows);
    let row = rows.find(|row| row.state == State::Running)?;
    let start = format!("still {}", row.name);
    Some(match row.details.is_empty() {
        true => start,
        false => format!("{start}: {}", row.details),
    })
}

/// The lines that are written again and again.
#[derive(Debug)]
struct Screen {
    style: Style,
    /// Whether the terminal cuts lines when its window becomes narrower, as xterm and GNU screen do.
    cuts: bool,
    drawn: Mutex<Drawn>,
}

#[derive(Debug, Default)]
struct Drawn {
    lines: Vec<String>,
    /// The columns that the terminal had.
    columns: usize,
    /// Nothing more is written.
    is_over: bool,
}

impl Screen {
    fn draw(&self, lines: &[String], columns: usize) {
        let mut drawn = lock(&self.drawn);
        if drawn.is_over || (drawn.lines == lines && drawn.columns == columns) {
            return;
        }
        write(&self.again(&drawn, lines, columns));
        drawn.lines = lines.to_vec();
        drawn.columns = columns;
    }

    /// Something else to say, which stays above the lines. They come again with the next picture.
    fn say(&self, text: &str) {
        let mut drawn = lock(&self.drawn);
        let gone = self.gone(&mut drawn);
        write(&format!("{gone}{}\n", printable(text)));
    }

    fn end(&self, drawn: &mut Drawn) {
        write(&self.gone(drawn));
        drawn.is_over = true;
    }

    /// What takes the lines away.
    fn gone(&self, drawn: &mut Drawn) -> String {
        let columns = style::room().map_or(drawn.columns, |(columns, _)| columns);
        let text = self.again(drawn, &[], columns);
        drawn.lines.clear();
        text
    }

    /// What writes lines over the ones that are there. The cursor is below them, before and after.
    fn again(&self, drawn: &Drawn, lines: &[String], columns: usize) -> String {
        let mut out = String::new();
        if !drawn.lines.is_empty() {
            // In a window that has become narrower, a line takes several.
            let columns_now = if self.cuts {
                usize::MAX
            } else {
                columns.max(1)
            };
            let widths = drawn.lines.iter().map(|line| width(line).max(1));
            let rows: usize = widths.map(|width| width.div_ceil(columns_now)).sum();
            out = format!("\r\x1b[{rows}A");
            if columns != drawn.columns {
                out.push_str("\x1b[J");
            }
        }
        for line in lines {
            out.push_str(line);
            out.push_str("\x1b[K\n");
        }
        if drawn.lines.len() > lines.len() && columns == drawn.columns {
            out.push_str("\x1b[J");
        }
        out
    }
}

fn write(text: &str) {
    if !text.is_empty() {
        // In one piece, so that nobody sees half of it. If nobody can read it, there is nothing left to do.
        let _ = io::stderr().write_all(text.as_bytes());
    }
}

/// One line: what it is about, how long that has taken, and what there is to say.
struct Row {
    name: &'static str,
    state: State,
    time: Option<Duration>,
    details: String,
    /// How much is finished, of how much.
    bar: Option<(usize, usize)>,
}

/// The lines for people who wait, for a terminal with so many columns and lines.
fn live(parts: &[Part], (columns, height): (usize, usize), style: Style) -> Vec<String> {
    let rows: Vec<Row> = parts.iter().flat_map(rows).collect();
    // The cursor needs a line, too. What is finished goes first.
    let hidden = rows.len().saturating_sub(height.saturating_sub(1));
    let rows = &rows[hidden..];
    // A time that doesn't change any more fits to those of its steps.
    let times = rows.iter().map(|row| match row.time {
        Some(time) if row.state == State::Done => exact(time),
        Some(time) => short(time),
        None => String::new(),
    });
    let times: Vec<String> = times.collect();
    let names = rows.iter().map(|row| row.name.len()).max().unwrap_or(0);
    let longest = times.iter().map(String::len).max().unwrap_or(0);
    // In the last column, some terminals begin a new line.
    let room = columns.saturating_sub(1).min(WIDEST);
    let lines = rows.iter().zip(times).map(|(row, time)| {
        let start = format!("  {:names$}  {time:>longest$}", row.name);
        let mut left = room.saturating_sub(width(&start) + 2);
        let mut bar = String::new();
        // Some terminals take two columns for each of these characters, so there has to be room for that.
        if let Some((done, total)) = row.bar
            && left >= BAR * 2 + 2 + width(&row.details)
        {
            let full = (done * BAR).checked_div(total).unwrap_or(0).min(BAR);
            bar = style.info(&"━".repeat(full)) + &style.dim(&"─".repeat(BAR - full)) + "  ";
            left -= BAR + 2;
        }
        // A window without room for more has only the beginning of that.
        let start = match left {
            0 => style::cut(&start, room).into_owned(),
            _ => start + "  ",
        };
        let details = style::cut(&row.details, left);
        // Nobody sees spaces at the end, but they would be copied.
        match row.state {
            State::Running => format!("{start}{bar}{details}").trim_end().to_owned(),
            _ => style.dim(format!("{start}{details}").trim_end()),
        }
    });
    lines.collect()
}

/// The lines that stay after a build.
pub fn summary(parts: &[Part], style: Style) -> String {
    let rows: Vec<Row> = parts.iter().flat_map(rows).collect();
    let times: Vec<String> = rows
        .iter()
        .map(|row| exact(row.time.unwrap_or_default()))
        .collect();
    let names = rows.iter().map(|row| row.name.len()).max().unwrap_or(0);
    let longest = times.iter().map(String::len).max().unwrap_or(0);
    let mut out = String::new();
    for (row, time) in rows.iter().zip(times) {
        let start = format!("  {:names$}  {time:>longest$}  ", row.name);
        let text = style.wrap(&row.details, start.len(), start.len());
        for line in format!("{start}{text}").lines() {
            out.push_str(&style.dim(line.trim_end()));
            out.push('\n');
        }
    }
    out
}

/// Whether anybody would see a summary.
pub fn is_seen() -> bool {
    io::stderr().is_terminal()
}

/// A named part has one line, and each step that belongs to none.
fn rows(part: &Part) -> Vec<Row> {
    if part.name.is_empty() {
        let steps = part.steps.iter().filter(|step| is_worth_a_word(step));
        return steps.map(row_of_step).collect();
    }
    let running = part.steps.iter().find(|step| step.is_running);
    let (details, bar) = match (part.state, running) {
        (State::Waiting, _) => ("waiting".to_owned(), None),
        (State::Running, Some(step)) => {
            let name = with_detail(step);
            let counts = counts(step);
            let text = if counts.is_empty() {
                name
            } else {
                format!("{name}, {counts}")
            };
            (text, bar_of(step))
        }
        // Something between two steps.
        (State::Running, None) => (String::new(), None),
        (State::Done, _) => {
            let steps = part.steps.iter().filter(|step| is_worth_a_word(step));
            let steps = steps.map(|step| {
                let name = step.what.name();
                let text = match step.time {
                    // Everything was in the cache.
                    time if time < SHORTEST => name.to_owned(),
                    time => format!("{name} {}", exact(time)),
                };
                match counts(step) {
                    counts if counts.is_empty() || step.what == What::Generating => text,
                    counts => format!("{text} ({counts})"),
                }
            });
            (steps.collect::<Vec<_>>().join(", "), None)
        }
    };
    vec![Row {
        name: part.name,
        state: part.state,
        time: (part.state != State::Waiting).then_some(part.time),
        details,
        bar,
    }]
}

fn row_of_step(step: &Taken) -> Row {
    Row {
        name: step.what.name(),
        state: if step.is_running {
            State::Running
        } else {
            State::Done
        },
        time: Some(step.time),
        details: match counts(step) {
            counts if !step.is_running || step.detail.is_empty() => counts,
            counts if counts.is_empty() => printable(&step.detail).into_owned(),
            counts => format!("{counts}, {}", printable(&step.detail)),
        },
        bar: bar_of(step),
    }
}

fn is_worth_a_word(step: &Taken) -> bool {
    step.is_running || step.time >= SHORTEST || step.kept > 0
}

fn bar_of(step: &Taken) -> Option<(usize, usize)> {
    (step.is_running && step.total > 1).then_some((step.done, step.total))
}

fn with_detail(step: &Taken) -> String {
    let name = step.what.name();
    match step.what {
        // Otherwise people think that something is wrong.
        What::Runtime => format!("{name}, which takes some minutes the first time"),
        _ if step.detail.is_empty() => name.to_owned(),
        _ => format!("{name} {}", step.detail),
    }
}

/// `31 of 52 files`, `52 files, 20 from the cache`, `214 files, 61,000 lines, 196,000 lines a second`
fn counts(step: &Taken) -> String {
    let unit = step.what.unit();
    if step.is_running && step.total > 0 {
        return format!("{} of {}", thousands(step.done), count(step.total, unit));
    }
    if step.what == What::Linking {
        let is_kept = step.done > 0 && step.kept == step.done;
        return if is_kept { "from the cache" } else { "" }.to_owned();
    }
    if step.done == 0 || (step.is_running && step.what == What::Packing) {
        return String::new();
    }
    let mut out = count(step.done, unit);
    if step.kept == step.done {
        out.push_str(", all from the cache");
    } else if step.kept > 0 {
        out.push_str(&format!(", {} from the cache", thousands(step.kept)));
    }
    if step.lines > 0 {
        out.push_str(&format!(", {}", count(step.lines, "line")));
        // While it goes on, nobody knows how many of them were looked at.
        if !step.is_running {
            let speed = step.lines as f64 / step.time.as_secs_f64().max(1e-3);
            out.push_str(&format!(", {} lines a second", thousands(rounded(speed))));
        }
    }
    out
}

/// A number with two digits that count. The next ones are different each time.
fn rounded(number: f64) -> usize {
    let digits = number.max(1.0).log10().floor() as i32;
    let unit = 10_f64.powi((digits - 1).max(0));
    ((number / unit).round() * unit) as usize
}

fn count(number: usize, unit: &str) -> String {
    let end = if number == 1 { "" } else { "s" };
    format!("{} {unit}{end}", thousands(number))
}

/// `61,240`
fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A time that changes while somebody looks: `0.3 s`, `1 min 12 s`.
fn short(time: Duration) -> String {
    match time.as_secs() {
        0..60 => {
            // Never more than has passed: 59.96 s would be 60.0 s.
            let tenths = time.as_millis() / 100;
            format!("{}.{} s", tenths / 10, tenths % 10)
        }
        seconds => minutes(seconds),
    }
}

/// A time that stays: `0.31 s`, `12.4 s`, `1 min 12 s`.
fn exact(time: Duration) -> String {
    match time.as_secs_f64() {
        seconds if seconds < 9.995 => format!("{seconds:.2} s"),
        seconds if seconds < 59.95 => format!("{seconds:.1} s"),
        seconds => minutes(seconds.round() as u64),
    }
}

fn minutes(seconds: u64) -> String {
    format!("{} min {:02} s", seconds / 60, seconds % 60)
}
