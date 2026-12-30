//! Linux and the BSDs, with Wayland or X11.
//!
//! One thread waits in `poll` for the display server, the desktop's message bus, the program's other threads and the next timer. When
//! nothing happens there is nothing to wait for but these, so an idle program doesn't run at all.

mod awake;
mod bus;
mod dl;
mod exchange;
mod forms;
mod locale;
mod location;
mod memory;
mod notes;
mod portal;
mod session;
mod settings;
mod single;
mod uri;
mod wake;
#[cfg(feature = "wayland")]
mod wayland;
#[cfg(feature = "x11")]
#[allow(non_upper_case_globals, non_snake_case)] // The names of C and of the server.
#[cfg_attr(target_pointer_width = "32", allow(clippy::unnecessary_cast))]
// Its numbers are as wide as a pointer.
mod x11;
#[cfg(feature = "wayland")]
mod xkb;

#[cfg(feature = "accessibility")]
mod access;

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use mosaic_abi::Tap;

use crate::app::{App, PixelFormat, Target};
use crate::event::{Appearance, Event, Notice, RequestId};
use crate::geometry::Damage;
use crate::options::{Notification, Options, WindowId};
use crate::shell::{Backend, Error, Shell};
use awake::Awake;
use exchange::{Copied, Done, TypesDone};
pub(crate) use forms::{clipboard_forms, offer_clipboard, read_clipboard_as};
use memory::Memory;
use notes::Notes;
use portal::Portal;
use session::Session;
use settings::Settings;
use single::{Single, Start};
pub(crate) use wake::Wake;

/// X11 or Wayland, chosen when the program starts.
pub(crate) type Native = dyn Desktop;

/// The user's first language.
#[allow(clippy::unnecessary_wraps)] // Other systems may not know it.
pub(crate) fn language() -> Option<String> {
    Some(locale::language())
}

/// Milliseconds on the system's monotonic clock, which event times use too.
pub(crate) fn now() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` is valid for writing.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut t) };
    t.tv_sec as f64 * 1000.0 + t.tv_nsec as f64 / 1e6
}

/// The full time for the low 32 bits of milliseconds that display servers send. They use the same clock in practice; when the result would be
/// unlikely (another machine's server) it is the current time.
fn event_time(low: u32) -> f64 {
    restore_time(low, now())
}

fn restore_time(low: u32, now: f64) -> f64 {
    let age = (now as u64 as u32).wrapping_sub(low) as i32;
    if (-5..=10_000).contains(&age) {
        (now.floor() - f64::from(age)).min(now)
    } else {
        now
    }
}

/// What the name of a type begins with that says that a copy is ours.
const MARK: &str = "application/x-mosaic-copy-";

/// Where text is pasted from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// What was copied by a command.
    Clipboard,
    /// What was selected with the mouse, for its middle button.
    Primary,
}

/// What the loop has to tell the program.
pub(crate) enum Item {
    Event(WindowId, Event),
    Notice(Notice),
    /// An assistive program needs the tree of a window.
    #[cfg(feature = "accessibility")]
    Tree(WindowId),
}

/// Something that has connections of its own to a message bus, because the program uses it. The loop only knows it by this, so that its code isn't even
/// there in programs that never ask for it.
trait Service {
    /// What to wait for. Negative descriptors are nothing.
    fn descriptors(&self) -> [libc::pollfd; 2];

    /// Whether something has arrived already, so that nobody may sleep now.
    fn has_waiting(&self) -> bool;

    /// When to look again, even if nothing arrives.
    fn deadline(&self) -> Option<f64> {
        None
    }

    /// Handles what arrived.
    fn pump(&mut self, queue: &mut VecDeque<Item>);
}

/// Hears of sleep and of the end of the session.
trait Watching: Service {
    /// Whether the program doesn't know yet that this is the end.
    fn ends(&mut self) -> bool;

    /// The program has heard of sleep or of the end, and has done what it wanted to do.
    fn heard(&mut self, end: bool);

    /// Whether the program is to end now.
    fn is_over(&self) -> bool;
}

/// Shows notifications.
trait Showing: Service {
    fn show(&mut self, request: RequestId, notification: Notification, queue: &mut VecDeque<Item>);

    fn withdraw(&mut self, request: RequestId);

    /// Says whether there is a service that shows them. None does it at a time.
    fn look_for(&mut self, request: RequestId, queue: &mut VecDeque<Item>);

    /// What lets a window have the focus after a click.
    fn take_token(&mut self) -> Option<String>;

    /// Sends what is still to be sent before the program ends.
    fn finish(&mut self);
}

/// Keeps the screen on.
trait Staying: Service {
    fn keep(&mut self, on: bool, queue: &mut VecDeque<Item>);
}

/// Knows where the device is.
trait Locating: Service {
    fn ask(&mut self, exact: bool, queue: &mut VecDeque<Item>);

    fn locate(&mut self, exact: Option<bool>, queue: &mut VecDeque<Item>);
}

fn poll_for(bus: Option<&bus::Bus>) -> libc::pollfd {
    libc::pollfd {
        fd: bus.map_or(-1, bus::Bus::descriptor),
        events: match bus {
            Some(bus) if bus.wants_to_write() => libc::POLLIN | libc::POLLOUT,
            _ => libc::POLLIN,
        },
        revents: 0,
    }
}

/// What X11 and Wayland share.
pub(crate) struct Common {
    options: Options,
    queue: VecDeque<Item>,
    wake: Arc<Wake>,
    wake_at: Option<f64>,
    quit: bool,
    next_window: u32,
    appearance: Appearance,
    portal: Portal,
    /// Hears of sleep and of the end of the session, if the program wants that.
    session: Option<Box<dyn Watching>>,
    /// The program's notifications, from the first one on.
    notes: Option<Box<dyn Showing>>,
    /// Keeps the screen on, from the first time on that the program wants it.
    awake: Option<Box<dyn Staying>>,
    /// Knows where the device is, from the first question on.
    location: Option<Box<dyn Locating>>,
    /// Hears of other starts, if the program is there only once.
    single: Option<Single>,
    /// Lets one of our windows have the focus, because the user has clicked something of ours that isn't a window.
    token: Option<String>,
    #[cfg(feature = "accessibility")]
    access: access::Access,
}

pub(crate) fn watch_session(backend: &mut dyn Backend) {
    let common = backend.common();
    if common.session.is_none() {
        let session = Session::new(&common.options, common.wake.clone());
        common.session = Some(Box::new(session));
    }
}

/// Computers have nothing for it.
pub(crate) fn tap(_: Tap) {}

pub(crate) fn keep_awake(backend: &mut dyn Backend, on: bool) {
    let common = backend.common();
    if common.awake.is_none() && !on {
        return;
    }
    let options = &common.options;
    let awake = common
        .awake
        .get_or_insert_with(|| Box::new(Awake::new(options)));
    awake.keep(on, &mut common.queue);
}

/// The system has no place for the reason.
pub(crate) fn ask_location(backend: &mut dyn Backend, exact: bool, _: &str) {
    let common = backend.common();
    let options = &common.options;
    let location = common
        .location
        .get_or_insert_with(|| Box::new(location::Location::new(options)));
    location.ask(exact, &mut common.queue);
}

pub(crate) fn locate(backend: &mut dyn Backend, exact: Option<bool>) {
    let common = backend.common();
    let options = &common.options;
    let location = common
        .location
        .get_or_insert_with(|| Box::new(location::Location::new(options)));
    location.locate(exact, &mut common.queue);
}

/// Shows it, or shows it instead of the one that has the number already.
pub(crate) fn show_notification(
    backend: &mut dyn Backend,
    request: RequestId,
    notification: Notification,
) {
    let common = backend.common();
    let options = &common.options;
    let notes = common
        .notes
        .get_or_insert_with(|| Box::new(Notes::new(options)));
    notes.show(request, notification, &mut common.queue);
}

pub(crate) fn withdraw_notification(backend: &mut dyn Backend, request: RequestId) {
    if let Some(notes) = &mut backend.common().notes {
        notes.withdraw(request);
    }
}

/// There is nothing that shows one later, so this only tells whether the program can do it.
pub(crate) fn plan_notification(
    backend: &mut dyn Backend,
    request: RequestId,
    _: &str,
    _: std::time::SystemTime,
    _: Notification,
) {
    let common = backend.common();
    let options = &common.options;
    let notes = common
        .notes
        .get_or_insert_with(|| Box::new(Notes::new(options)));
    notes.look_for(request, &mut common.queue);
}

pub(crate) fn withdraw_planned(_: &mut dyn Backend, _: &str) {}

/// The server tells whoever has shown a notification, and nobody when that program has ended.
pub(crate) fn hear_places(_: &mut dyn Backend) {}

impl Common {
    /// `settings` is where to put what the user has set.
    fn new(options: Options, settings: Settings) -> Result<Self, Error> {
        let mut appearance = Appearance {
            language: locale::language(),
            ..Appearance::default()
        };
        let wake = Arc::new(Wake::new()?);
        let portal = Portal::connect(wake.clone(), settings, &mut appearance);
        Ok(Self {
            #[cfg(feature = "accessibility")]
            access: access::Access::new(&options),
            session: None,
            notes: None,
            awake: None,
            location: None,
            single: None,
            token: None,
            options,
            queue: VecDeque::new(),
            wake,
            wake_at: None,
            quit: false,
            next_window: 0,
            appearance,
            portal,
        })
    }

    fn window_id(&mut self) -> WindowId {
        self.next_window += 1;
        WindowId(self.next_window)
    }

    fn event(&mut self, window: WindowId, event: Event) {
        self.queue.push_back(Item::Event(window, event));
    }

    fn notice(&mut self, notice: Notice) {
        self.queue.push_back(Item::Notice(notice));
    }

    /// Whether the middle button pastes: when the program takes part in it, and the user hasn't turned it off in GNOME.
    fn pastes_primary(&self) -> bool {
        self.options.primary_selection && !self.portal.settings.no_primary
    }

    /// Reads what arrived from the message buses.
    fn pump(&mut self) {
        self.portal.pump(&mut self.appearance, &mut self.queue);
        #[cfg(feature = "accessibility")]
        {
            if let Some(address) = self.portal.accessibility.take() {
                self.access.switch(address);
            }
            self.access.pump(&mut self.queue);
        }
        if let Some(session) = &mut self.session {
            session.pump(&mut self.queue);
            self.quit |= session.is_over();
        }
        if let Some(notes) = &mut self.notes {
            notes.pump(&mut self.queue);
            if let Some(token) = notes.take_token() {
                self.token = Some(token);
            }
        }
        if let Some(awake) = &mut self.awake {
            awake.pump(&mut self.queue);
        }
        if let Some(location) = &mut self.location {
            location.pump(&mut self.queue);
        }
        if let Some(single) = &mut self.single {
            single.pump(&mut self.queue);
            if let Some(token) = single.take_token() {
                self.token = Some(token);
            }
        }
    }

    /// What listens to more than the portal does.
    fn services(&self) -> impl Iterator<Item = &dyn Service> {
        let session = self.session.as_deref().map(|s| s as &dyn Service);
        session
            .into_iter()
            .chain(self.notes.as_deref().map(|n| n as &dyn Service))
            .chain(self.awake.as_deref().map(|a| a as &dyn Service))
            .chain(self.location.as_deref().map(|l| l as &dyn Service))
            .chain(self.single.as_ref().map(|s| s as &dyn Service))
    }

    /// Gets files that came as keys.
    fn retrieve(&mut self, keyed: &mut Vec<exchange::Keyed>) {
        for files in keyed.drain(..) {
            self.portal.retrieve_files(files, &mut self.queue);
        }
    }

    /// Whether [`App::wake`] is due. Asking resets it.
    fn take_wake(&mut self) -> bool {
        let mut due = self.wake.take();
        if self.wake_at.is_some_and(|t| t <= now()) {
            self.wake_at = None;
            due = true;
        }
        due
    }
}

/// A buffer to draw a frame into, and what is needed to show it.
pub(crate) struct Canvas {
    /// None when the program draws with a GPU.
    memory: Option<Rc<Memory>>,
    previous: Option<Rc<Memory>>,
    width: u32,
    height: u32,
    stride: u32,
    scale: f32,
    age: u32,
    stale: Damage,
    time: f64,
}

impl Canvas {
    fn target(&mut self) -> Target<'_> {
        let len = self.stride as usize * self.height as usize;
        // SAFETY: `memory` is large enough by construction and stays alive as long as this borrow of the canvas. Nothing in this
        // process reads or writes it while a frame is drawn, and the display server only reads buffers that were given to it, which this
        // one isn't at the moment.
        let pixels = match &self.memory {
            Some(memory) => unsafe { std::slice::from_raw_parts_mut(memory.pixels(len), len) },
            None => &mut [],
        };
        let previous = self.previous.as_ref().map(|memory| {
            // SAFETY: as above. It is another buffer than `memory`, and only read.
            unsafe { std::slice::from_raw_parts(memory.pixels(len).cast_const(), len) }
        });
        Target {
            pixels,
            width: self.width,
            height: self.height,
            stride: self.stride,
            format: PixelFormat::Bgra,
            scale: self.scale,
            age: self.age,
            stale: self.stale,
            time: self.time,
            previous,
        }
    }
}

/// What the loop needs from X11 or Wayland besides what programs ask for.
pub(crate) trait Desktop: Backend {
    /// The connection to the display server.
    fn descriptor(&self) -> i32;

    /// Reads events that arrived, without waiting. Fails when the server is gone.
    fn pump(&mut self) -> Result<(), Error>;

    /// Sends what was requested. True when events are already waiting in memory, so that `poll` wouldn't notice them.
    fn flush(&mut self) -> bool;

    /// Puts something of ours on the clipboard.
    fn copy(&mut self, what: Rc<dyn Copied>);

    /// Asks which types are on the clipboard.
    fn read_types(&mut self, done: TypesDone);

    /// Asks for the first of these types that is on the clipboard.
    fn read_as(&mut self, names: Vec<String>, done: Done);

    /// Pipes to other programs that text goes through.
    fn transfers(&self) -> Vec<libc::pollfd> {
        Vec::new()
    }

    /// Does what is due and says when to come back.
    fn timers(&mut self, now: f64) -> Option<f64>;

    /// A window that wants a frame and can have one now.
    fn ready(&mut self, now: f64) -> Option<WindowId>;

    /// Finds a buffer for the next frame.
    fn begin_frame(&mut self, window: WindowId) -> Option<Canvas>;

    /// Shows a frame.
    fn end_frame(&mut self, window: WindowId, canvas: Canvas, damage: Damage);

    /// Draws parts of a window that the program doesn't, with its help for the title.
    fn decorate(&mut self, _app: &mut dyn App) {}

    /// The user changed between light and dark, or something else that windows show without the program: buttons of title bars, the pointer.
    fn theme_changed(&mut self);

    /// How assistive programs count in a window: how many of its pixels are one of theirs, and how much of the window is above the content, in
    /// theirs.
    #[cfg(feature = "accessibility")]
    fn units(&self, _window: WindowId) -> (f32, f32) {
        (1.0, 0.0)
    }

    /// The last thing before the program ends.
    fn finish(&mut self) {}
}

/// Runs the program until its last window is closed.
pub(crate) fn run(options: Options, mut app: Box<dyn App>) -> Result<(), Error> {
    let single = match single::begin(&options) {
        Start::IsElsewhere => return Ok(()),
        Start::Goes(single) => single.map(|single| *single),
    };
    let mut shell = Shell::new(connect(options)?);
    shell.backend.common().single = single;
    app.start(&mut shell);
    let result = turn_until_done(&mut shell, &mut *app);
    // The display server has ended, and with it the session.
    if result.is_err()
        && let Some(session) = &mut shell.backend.common().session
        && session.ends()
    {
        app.notice(&mut shell, Notice::Ending);
    }
    // While there are still windows, which a GPU library may have to let go of.
    drop(app);
    if result.is_ok() {
        if let Some(notes) = &mut shell.backend.common().notes {
            notes.finish();
        }
        shell.backend.finish();
    }
    result
}

fn connect(options: Options) -> Result<Box<Native>, Error> {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let forced = std::env::var("MOSAIC_DISPLAY").unwrap_or_default();
    let mut problem = Error::new("no display server: neither WAYLAND_DISPLAY nor DISPLAY is set");
    #[cfg(feature = "wayland")]
    if forced != "x11" && (set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET") || forced == "wayland") {
        match wayland::Wayland::connect(options.clone()) {
            Ok(backend) => return Ok(Box::new(backend)),
            Err(error) => problem = error,
        }
    }
    #[cfg(feature = "x11")]
    if forced != "wayland" && (set("DISPLAY") || forced == "x11") {
        match x11::X11::connect(options) {
            Ok(backend) => return Ok(Box::new(backend)),
            Err(error) => problem = error,
        }
    }
    Err(problem)
}

fn turn_until_done(shell: &mut Shell, app: &mut dyn App) -> Result<(), Error> {
    loop {
        shell.backend.pump()?;
        shell.backend.common().pump();
        if std::mem::take(&mut shell.backend.common().portal.restyled) {
            shell.backend.theme_changed();
        }
        while let Some(item) = shell.backend.common().queue.pop_front() {
            deliver(shell, app, item);
        }
        if shell.backend.common().take_wake() {
            app.wake(shell);
        }
        #[cfg(feature = "accessibility")]
        if shell.backend.common().access.is_on() {
            let open = shell.backend.windows();
            let units: Vec<_> = open.iter().map(|&w| shell.backend.units(w)).collect();
            let common = shell.backend.common();
            common.access.sync(&open, &units, &mut common.queue);
        }
        shell.backend.decorate(app);
        while let Some(window) = shell.backend.ready(now()) {
            if let Some(mut canvas) = shell.backend.begin_frame(window) {
                let damage = app.frame(shell, window, canvas.target());
                shell.backend.end_frame(window, canvas, damage);
            }
        }
        let common = shell.backend.common();
        let (quit, keep) = (common.quit, common.options.keep_running);
        if quit || (!keep && shell.backend.windows().is_empty()) {
            return Ok(());
        }
        if let Some(single) = &mut shell.backend.common().single {
            single.goes_on();
        }
        wait(&mut *shell.backend)?;
    }
}

fn deliver(shell: &mut Shell, app: &mut dyn App, item: Item) {
    match item {
        // Events of a window that was closed meanwhile.
        Item::Event(window, _) if shell.backend.metrics(window).is_none() => {}
        Item::Event(window, event) => {
            #[cfg(feature = "accessibility")]
            {
                let scale = shell.metrics(window).scale;
                shell.backend.common().access.notice(window, &event, scale);
            }
            app.event(shell, window, event);
        }
        Item::Notice(notice) => {
            if notice == Notice::Appearance {
                shell.backend.theme_changed();
            }
            let is_end = notice == Notice::Ending;
            let is_awaited = is_end || notice == Notice::Sleep;
            app.notice(shell, notice);
            if is_awaited && let Some(session) = &mut shell.backend.common().session {
                session.heard(is_end);
            }
        }
        #[cfg(feature = "accessibility")]
        Item::Tree(window) => {
            if shell.backend.metrics(window).is_some()
                && let Some(update) = app.accessibility(shell, window)
            {
                shell.backend.update_accessibility(window, update);
            }
        }
    }
}

/// Waits until there is something to do.
fn wait(backend: &mut Native) -> Result<(), Error> {
    let now = now();
    let mut deadline = backend.timers(now);
    let display = backend.descriptor();
    let mut fds = backend.transfers();
    let common = backend.common();
    let mut soonest = |time: Option<f64>| {
        if let Some(t) = time {
            deadline = Some(deadline.map_or(t, |d: f64| d.min(t)));
        }
    };
    soonest(common.wake_at);
    soonest(common.portal.deadline());
    for service in common.services() {
        fds.extend(service.descriptors());
        soonest(service.deadline());
    }
    let ours = [
        display,
        common.wake.descriptor(),
        common.portal.descriptor(),
        -1,
    ];
    fds.splice(
        0..0,
        ours.map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        }),
    );
    if common.portal.wants_to_write() {
        fds[2].events |= libc::POLLOUT;
    }
    #[cfg(feature = "accessibility")]
    {
        fds[3].fd = common.access.descriptor();
        if common.access.wants_to_write() {
            fds[3].events |= libc::POLLOUT;
        }
    }
    let busy = !common.queue.is_empty()
        || common.portal.has_waiting()
        || common.services().any(Service::has_waiting);
    #[cfg(feature = "accessibility")]
    let busy = busy || common.access.has_waiting();
    // Last, because everything above may have sent something, and waiting for answers may have read events.
    if backend.flush() || busy {
        return Ok(());
    }
    // Not in whole milliseconds, as `poll` has them: frames would be up to one too late, and not all by the same time.
    let timeout = deadline.map(|t| {
        let left = (t - now).clamp(0.0, 3_600_000.0);
        libc::timespec {
            tv_sec: (left / 1000.0) as _,
            tv_nsec: (left % 1000.0 * 1e6) as _,
        }
    });
    let timeout = timeout
        .as_ref()
        .map_or(std::ptr::null(), std::ptr::from_ref);
    let count = fds.len() as libc::nfds_t;
    // SAFETY: `fds` is valid for its length, and entries with negative descriptors are ignored. The time lives until the end of this function.
    // Without a set, no signal is held back.
    let n = unsafe { libc::ppoll(fds.as_mut_ptr(), count, timeout, std::ptr::null()) };
    if n < 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(Error::new(format!("poll: {error}")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_events_are_completed() {
        let now = 5_000_000_123.75;
        let low = (now as u64 as u32).wrapping_sub(20);
        assert_eq!(restore_time(low, now), 5_000_000_103.0);
        // Another clock, and one that wrapped around just now.
        assert_eq!(restore_time(low.wrapping_sub(1 << 30), now), now);
        let now = 4_294_967_300.5; // 2^32 + 4.5
        assert_eq!(restore_time(u32::MAX, now), 4_294_967_295.0);
        // Never later than now.
        assert_eq!(restore_time(4, 4.5), 4.0);
        assert_eq!(restore_time(6, 4.5), 4.5);
    }
}
