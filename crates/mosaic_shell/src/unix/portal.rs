//! Services of the desktop on the session's message bus: preferences, file dialogs, opening addresses, and whether assistive programs are in use.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use super::bus::{Bus, DAEMON, Kind, Message, Reader, Writer};
use super::settings::{self, Changed, Settings};
use super::{Item, Wake, now, uri};
use crate::event::{Appearance, Drop, Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::{Dialog, DialogKind, WindowId};

pub(super) const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub(super) const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
/// KDE's news about its files.
const KDE_NEWS: &str = "org.kde.kconfig.notify";
/// GNOME's news about its settings.
const GNOME_NEWS: &str = "ca.desrt.dconf.Writer";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";
#[cfg(feature = "accessibility")]
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
#[cfg(feature = "accessibility")]
const A11Y: &str = "org.a11y.Bus";
#[cfg(feature = "accessibility")]
const A11Y_PATH: &str = "/org/a11y/bus";

/// How long the first picture may wait for the user's preferences, in milliseconds. The service answers in about one when it runs already; if it
/// doesn't, nobody waits for it.
const PATIENCE: f64 = 150.0;
/// When to look for the preferences elsewhere, in milliseconds. A portal that waits for another service is silent for half a minute.
const SILENT: f64 = 2_000.0;
/// How long a service may take to answer, in milliseconds. That is enough to start it.
const LATE: f64 = 25_000.0;

/// Files that were dropped at a place in a window, but only as a key.
pub(super) struct Keyed {
    pub(super) window: WindowId,
    pub(super) position: Point,
    pub(super) key: String,
}

/// A call without an answer yet.
enum Pending {
    /// Who the portal is.
    Owner,
    /// Also when to look elsewhere, if nobody has done it yet.
    Settings(Option<f64>),
    /// Also the time when we don't wait any longer.
    Dialog(RequestId, Dialog, f64),
    /// Files that were dropped here, and until when we wait for them.
    Files(WindowId, Point, f64),
    #[cfg(feature = "accessibility")]
    A11yRunning,
    #[cfg(feature = "accessibility")]
    A11yStatus,
    #[cfg(feature = "accessibility")]
    A11yAddress,
}

impl Pending {
    fn deadline(&self) -> Option<f64> {
        match self {
            Self::Settings(end) => *end,
            Self::Dialog(_, _, end) | Self::Files(_, _, end) => Some(*end),
            _ => None,
        }
    }
}

type Finished = Arc<Mutex<Vec<(RequestId, Vec<PathBuf>)>>>;

/// The connection to the desktop's services. Without a message bus dialogs still work, through other programs.
pub(super) struct Portal {
    bus: Option<Bus>,
    pending: Vec<(u32, Pending)>,
    /// Dialogs that are open, by the path of their request.
    dialogs: Vec<(String, RequestId)>,
    /// We hear of what happens with dialogs.
    listening: bool,
    /// Who is the portal, by the name that nobody else on the bus can have. Empty when there is none.
    owner: String,
    wake: Arc<Wake>,
    finished: Finished,
    pub(super) settings: Settings,
    /// Something in the style of the settings has changed.
    pub(super) restyled: bool,
    /// The settings also come from outside of the portal.
    elsewhere: bool,
    /// What GNOME's program for settings has said, when there is no portal.
    gnome: Arc<Mutex<Option<String>>>,
    /// It has been asked, and whether it has to be asked again because something changed meanwhile.
    asking_gnome: Option<bool>,
    /// News about accessibility: the address of its bus, or none when it was switched off.
    #[cfg(feature = "accessibility")]
    pub(super) accessibility: Option<Option<String>>,
}

impl Portal {
    /// Connects, and reads the user's preferences.
    pub(super) fn connect(
        wake: Arc<Wake>,
        settings: Settings,
        appearance: &mut Appearance,
    ) -> Self {
        let mut portal = Self {
            bus: Bus::session(),
            pending: Vec::new(),
            dialogs: Vec::new(),
            listening: false,
            owner: String::new(),
            wake,
            finished: Finished::default(),
            settings,
            restyled: false,
            elsewhere: false,
            gnome: Arc::default(),
            asking_gnome: None,
            #[cfg(feature = "accessibility")]
            accessibility: None,
        };
        let Some(bus) = &mut portal.bus else {
            portal.look_elsewhere(appearance);
            return portal;
        };
        listen_to(bus, SETTINGS, "SettingChanged");
        bus.listen(&format!(
            "type='signal',sender='{DAEMON}',member='NameOwnerChanged',arg0='{PORTAL}'"
        ));
        #[cfg(feature = "accessibility")]
        {
            bus.listen("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.a11y.Bus'");
            bus.listen("type='signal',path='/org/a11y/bus',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged'");
            // Not asking the service itself, because that would start it.
            let call = ask_owner(bus, A11Y);
            portal.pending.push((call, Pending::A11yRunning));
        }
        let call = ask_owner(bus, PORTAL);
        match bus.answer(call, PATIENCE) {
            Some(answer) => portal.owner = answer.body().string().unwrap_or_default().to_owned(),
            // There is none, or the bus is busy.
            None => portal.pending.push((call, Pending::Owner)),
        }
        let call = bus.call(PORTAL, PORTAL_PATH, SETTINGS, "ReadAll", "as", |w| {
            w.array(4, |w| settings::GROUPS.iter().for_each(|g| w.string(g)));
        });
        let answer = if portal.owner.is_empty() {
            None
        } else {
            bus.answer(call, PATIENCE)
        };
        match answer {
            Some(answer) => portal.restyled = portal.settings_answered(&answer, appearance).style,
            None => {
                let pending = Pending::Settings(Some(now() + SILENT));
                portal.pending.push((call, pending));
                // The first picture doesn't wait for a service that isn't there yet, and KDE's files are read in no time.
                if let Some(files) = settings::kde_files() {
                    portal.settings.read_kde(&files, appearance);
                }
            }
        }
        portal
    }

    /// Lets the program hear of settings that have changed.
    fn tell(&mut self, changed: Changed, queue: &mut VecDeque<Item>) {
        self.restyled |= changed.style;
        if changed.appearance {
            queue.push_back(Item::Notice(Notice::Appearance));
        }
    }

    /// The service has said what is set, or that it can't.
    fn settings_answered(&mut self, answer: &Message, appearance: &mut Appearance) -> Changed {
        let mut known = false;
        let mut changed = Changed::default();
        if answer.kind == Some(Kind::Return) {
            (changed, known) = self.settings.read(answer, appearance);
        }
        if !known {
            let more = self.look_elsewhere(appearance);
            changed.appearance |= more.appearance;
            changed.style |= more.style;
        }
        changed
    }

    /// There is no portal that knows what the desktop looks like.
    fn look_elsewhere(&mut self, appearance: &mut Appearance) -> Changed {
        if std::mem::replace(&mut self.elsewhere, true) {
            return Changed::default();
        }
        let mut listen = |news: &str, more: &str| {
            if let Some(bus) = &mut self.bus {
                bus.listen(&format!("type='signal',interface='{news}',{more}"));
            }
        };
        if let Some(files) = settings::kde_files() {
            listen(KDE_NEWS, "path='/kdeglobals'");
            return self.settings.read_kde(&files, appearance);
        }
        if settings::is_gnome() {
            listen(GNOME_NEWS, "arg0path='/org/gnome/desktop/'");
            self.ask_gnome();
        }
        Changed::default()
    }

    /// Asks GNOME's program for settings, on a thread because it takes some time.
    fn ask_gnome(&mut self) {
        if let Some(again) = &mut self.asking_gnome {
            *again = true;
            return;
        }
        self.asking_gnome = Some(false);
        let (answer, wake) = (self.gnome.clone(), self.wake.clone());
        let has_bus = self.bus.is_some();
        std::thread::spawn(move || {
            let found = settings::gnome(has_bus);
            if let Ok(mut answer) = answer.lock() {
                *answer = Some(found);
            }
            wake.nudge();
        });
    }

    /// The settings from outside of the portal may be others now.
    fn settings_elsewhere(
        &mut self,
        news: Option<&Message>,
        appearance: &mut Appearance,
    ) -> Changed {
        let found = self.gnome.lock().ok().and_then(|mut found| found.take());
        if let Some(found) = found {
            if self.asking_gnome.take() == Some(true) {
                self.ask_gnome();
            }
            self.settings.read_gnome(&found, appearance)
        } else if news.is_some_and(|n| n.is_signal(GNOME_NEWS, "Notify")) {
            self.ask_gnome();
            Changed::default()
        } else if news.is_some_and(|n| n.is_signal(KDE_NEWS, "ConfigChanged"))
            && let Some(files) = settings::kde_files()
        {
            self.settings.read_kde(&files, appearance)
        } else {
            Changed::default()
        }
    }

    pub(super) fn descriptor(&self) -> i32 {
        self.bus.as_ref().map_or(-1, Bus::descriptor)
    }

    pub(super) fn wants_to_write(&self) -> bool {
        self.bus.as_ref().is_some_and(Bus::wants_to_write)
    }

    /// When to look again, even if nothing arrives.
    pub(super) fn deadline(&self) -> Option<f64> {
        self.pending
            .iter()
            .filter_map(|p| p.1.deadline())
            .reduce(f64::min)
    }

    pub(super) fn has_waiting(&self) -> bool {
        self.bus.as_ref().is_some_and(Bus::has_waiting)
    }

    /// Handles what arrived.
    pub(super) fn pump(&mut self, appearance: &mut Appearance, queue: &mut VecDeque<Item>) {
        if let Ok(mut finished) = self.finished.lock() {
            for (request, files) in finished.drain(..) {
                queue.push_back(Item::Notice(Notice::Dialog(request, files)));
            }
        }
        let changed = self.settings_elsewhere(None, appearance);
        self.tell(changed, queue);
        let Some(bus) = &mut self.bus else { return };
        let alive = bus.exchange();
        while let Some(message) = self.bus.as_mut().and_then(Bus::next) {
            self.handle(&message, appearance, queue);
        }
        if !alive {
            self.bus = None;
        }
        let now = now();
        let is_late = |p: &Pending| p.deadline().is_some_and(|end| !alive || end <= now);
        while let Some(i) = self.pending.iter().position(|p| is_late(&p.1)) {
            match self.pending.swap_remove(i) {
                (call, Pending::Settings(_)) => {
                    // The answer still counts when it comes.
                    self.pending.push((call, Pending::Settings(None)));
                    let changed = self.look_elsewhere(appearance);
                    self.tell(changed, queue);
                }
                (_, pending) => self.unanswered(pending, queue),
            }
        }
        if !alive {
            self.portal_ended(queue);
        }
    }

    /// Nobody can do what we have asked for.
    fn unanswered(&mut self, pending: Pending, queue: &mut VecDeque<Item>) {
        match pending {
            Pending::Dialog(request, dialog, _) => {
                if let Some(i) = self.dialogs.iter().position(|d| d.1 == request) {
                    let (path, _) = self.dialogs.swap_remove(i);
                    // In case it comes after all.
                    if let Some(bus) = &mut self.bus {
                        bus.call(PORTAL, &path, REQUEST, "Close", "", |_| {});
                    }
                }
                self.dialog_program(request, dialog);
            }
            Pending::Files(window, _, _) => {
                queue.push_back(Item::Event(window, Event::Drop(Drop::Left)));
            }
            _ => {}
        }
    }

    /// Nobody answers for the dialogs that were open.
    fn portal_ended(&mut self, queue: &mut VecDeque<Item>) {
        let pending = &self.pending;
        self.dialogs.retain(|(_, open)| {
            // The bus says about these that nobody has heard of them.
            let asked = |p: &(u32, Pending)| matches!(&p.1, Pending::Dialog(r, ..) if r == open);
            let keep = pending.iter().any(asked);
            if !keep {
                queue.push_back(Item::Notice(Notice::Dialog(*open, Vec::new())));
            }
            keep
        });
    }

    fn handle(
        &mut self,
        message: &Message,
        appearance: &mut Appearance,
        queue: &mut VecDeque<Item>,
    ) {
        match message.kind {
            Some(Kind::Return | Kind::Error) => {
                let Some(i) = self.pending.iter().position(|p| p.0 == message.reply_to) else {
                    return;
                };
                let (_, pending) = self.pending.swap_remove(i);
                self.answered(pending, message, appearance, queue);
            }
            Some(Kind::Call) => {
                if let Some(bus) = &mut self.bus {
                    bus.refuse(message, "org.freedesktop.DBus.Error.UnknownObject", "");
                }
            }
            Some(Kind::Signal) => {
                // Programs in a sandbox can send signals to everybody, too.
                let from_portal = message.sender == self.owner;
                if from_portal && message.is_signal(SETTINGS, "SettingChanged") {
                    let changed = self.settings.follow(message, appearance);
                    self.tell(changed, queue);
                } else if [KDE_NEWS, GNOME_NEWS].contains(&&*message.interface) {
                    let changed = self.settings_elsewhere(Some(message), appearance);
                    self.tell(changed, queue);
                } else if from_portal && message.is_signal(REQUEST, "Response") {
                    if let Some(i) = self.dialogs.iter().position(|d| d.0 == message.path) {
                        let (_, request) = self.dialogs.swap_remove(i);
                        // It can come before the answer to our call, which then says nothing new.
                        let same = |p: &(u32, Pending)| matches!(&p.1, Pending::Dialog(r, ..) if *r == request);
                        self.pending.retain(|p| !same(p));
                        let files = chosen_files(message.body()).unwrap_or_default();
                        queue.push_back(Item::Notice(Notice::Dialog(request, files)));
                    }
                } else if let Some((PORTAL, owner)) = new_owner(message) {
                    // Another one doesn't know the dialogs of the last.
                    owner.clone_into(&mut self.owner);
                    self.portal_ended(queue);
                } else {
                    #[cfg(feature = "accessibility")]
                    self.accessibility_signal(message);
                }
            }
            None => {}
        }
    }

    fn answered(
        &mut self,
        pending: Pending,
        answer: &Message,
        appearance: &mut Appearance,
        queue: &mut VecDeque<Item>,
    ) {
        let ok = answer.kind == Some(Kind::Return);
        match pending {
            Pending::Owner => {
                if ok && let Some(owner) = answer.body().string() {
                    owner.clone_into(&mut self.owner);
                }
            }
            Pending::Settings(_) => {
                let changed = self.settings_answered(answer, appearance);
                self.tell(changed, queue);
            }
            Pending::Dialog(..) | Pending::Files(..) if !ok => self.unanswered(pending, queue),
            Pending::Dialog(request, ..) => {
                // Very old services choose the path themselves.
                if let Some(path) = answer.body().string()
                    && let Some(open) = self.dialogs.iter_mut().find(|d| d.1 == request)
                {
                    path.clone_into(&mut open.0);
                }
            }
            Pending::Files(window, position, _) => {
                let files = strings(&mut answer.body()).unwrap_or_default();
                let drop = if files.is_empty() {
                    Drop::Left
                } else {
                    Drop::Dropped {
                        position,
                        files: files.into_iter().map(PathBuf::from).collect(),
                        text: None,
                    }
                };
                queue.push_back(Item::Event(window, Event::Drop(drop)));
            }
            #[cfg(feature = "accessibility")]
            Pending::A11yRunning => {
                if ok {
                    self.ask_accessibility();
                }
            }
            #[cfg(feature = "accessibility")]
            Pending::A11yStatus => {
                let mut body = answer.body();
                let enabled = ok && any_enabled(&mut body).unwrap_or(false);
                self.accessibility_enabled(enabled);
            }
            #[cfg(feature = "accessibility")]
            Pending::A11yAddress => {
                if ok && let Some(address) = answer.body().string() {
                    self.accessibility = Some(Some(address.to_owned()));
                }
            }
        }
    }

    /// Opens an address with the user's program for it.
    pub(super) fn open_url(&mut self, parent: &str, url: &str, token: Option<&str>) -> bool {
        if !is_sandboxed() {
            let mut command = program("xdg-open");
            command.arg(url);
            if let Some(token) = token {
                command.env("XDG_ACTIVATION_TOKEN", token);
            }
            if start(command, None) {
                return true;
            }
        }
        let Some(bus) = &mut self.bus else {
            return false;
        };
        let interface = "org.freedesktop.portal.OpenURI";
        bus.call(PORTAL, PORTAL_PATH, interface, "OpenURI", "ssa{sv}", |w| {
            w.string(parent);
            w.string(url);
            w.array(8, |w| {
                if let Some(token) = token {
                    w.entry("activation_token", "s");
                    w.string(token);
                }
            });
        });
        true
    }

    /// Asks for files that were dropped. The answer is an event of the window.
    pub(super) fn retrieve_files(&mut self, dropped: Keyed, queue: &mut VecDeque<Item>) {
        let Keyed {
            window,
            position,
            key,
        } = dropped;
        let Some(bus) = &mut self.bus else {
            queue.push_back(Item::Event(window, Event::Drop(Drop::Left)));
            return;
        };
        let call = bus.call(
            "org.freedesktop.portal.Documents",
            "/org/freedesktop/portal/documents",
            "org.freedesktop.portal.FileTransfer",
            "RetrieveFiles",
            "sa{sv}",
            |w| {
                w.string(&key);
                w.array(8, |_| {});
            },
        );
        let end = now() + LATE;
        let pending = Pending::Files(window, position, end);
        self.pending.push((call, pending));
    }

    /// Opens a file dialog. `parent` names the window it belongs to, in the form that portals define.
    pub(super) fn open_dialog(&mut self, parent: &str, request: RequestId, dialog: Dialog) {
        let Some(bus) = &mut self.bus else {
            self.dialog_program(request, dialog);
            return;
        };
        if !std::mem::replace(&mut self.listening, true) {
            listen_to(bus, REQUEST, "Response");
        }
        let token = format!("mosaic{}", request.0);
        let sender = bus.name.trim_start_matches(':').replace('.', "_");
        let path = format!("{PORTAL_PATH}/request/{sender}/{token}");
        let member = if dialog.kind == DialogKind::Save {
            "SaveFile"
        } else {
            "OpenFile"
        };
        let call = bus.call(PORTAL, PORTAL_PATH, FILE_CHOOSER, member, "ssa{sv}", |w| {
            w.string(parent);
            w.string(&dialog.title);
            write_dialog(w, &dialog, &token);
        });
        self.dialogs.push((path, request));
        let pending = Pending::Dialog(request, dialog, now() + LATE);
        self.pending.push((call, pending));
    }

    /// Without a portal: GNOME's or KDE's program for dialogs.
    fn dialog_program(&mut self, request: RequestId, dialog: Dialog) {
        let done = Done {
            request,
            finished: self.finished.clone(),
            wake: self.wake.clone(),
        };
        let mut programs = [zenity(&dialog), kdialog(&dialog)];
        if settings::desktop_is("KDE") {
            programs.reverse();
        }
        let started = programs.into_iter().any(|mut program| {
            ends_with_us(&mut program);
            start(program, Some(done.clone()))
        });
        if !started {
            done.finish(Vec::new());
        }
    }

    #[cfg(feature = "accessibility")]
    fn accessibility_signal(&mut self, message: &Message) {
        match new_owner(message) {
            Some((A11Y, "")) => self.accessibility_enabled(false),
            Some((A11Y, _)) => self.ask_accessibility(),
            // Whoever says it: the service itself is asked.
            None if message.path == A11Y_PATH
                && message.is_signal(PROPERTIES, "PropertiesChanged") =>
            {
                self.ask_accessibility();
            }
            _ => {}
        }
    }

    #[cfg(feature = "accessibility")]
    fn ask_accessibility(&mut self) {
        if let Some(bus) = &mut self.bus {
            let call = bus.call(A11Y, A11Y_PATH, PROPERTIES, "GetAll", "s", |w| {
                w.string("org.a11y.Status");
            });
            self.pending.push((call, Pending::A11yStatus));
        }
    }

    #[cfg(feature = "accessibility")]
    fn accessibility_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.accessibility = Some(None);
        } else if let Some(bus) = &mut self.bus {
            let call = bus.call(A11Y, A11Y_PATH, A11Y, "GetAddress", "", |_| {});
            self.pending.push((call, Pending::A11yAddress));
        }
    }
}

/// Whether the program runs in a Flatpak, where it can start no programs of the desktop and see few files.
pub(super) fn is_sandboxed() -> bool {
    std::env::var_os("FLATPAK_ID").is_some() || std::path::Path::new("/.flatpak-info").exists()
}

/// The name in the bus's news that it belongs to somebody else, and who that is.
pub(super) fn new_owner(message: &Message) -> Option<(&str, &str)> {
    // Everybody can send such a signal.
    if message.sender != DAEMON || !message.is_signal(DAEMON, "NameOwnerChanged") {
        return None;
    }
    let mut body = message.body();
    let (name, _, owner) = (body.string()?, body.string()?, body.string()?);
    Some((name, owner))
}

/// Asks who has a name. The answer is an error when nobody has it.
fn ask_owner(bus: &mut Bus, name: &str) -> u32 {
    let path = "/org/freedesktop/DBus";
    bus.call(DAEMON, path, DAEMON, "GetNameOwner", "s", |w| {
        w.string(name)
    })
}

/// Asks the bus for signals of the portal.
pub(super) fn listen_to(bus: &mut Bus, interface: &str, member: &str) {
    bus.listen(&format!(
        "type='signal',sender='{PORTAL}',interface='{interface}',member='{member}'"
    ));
}

/// Whether `IsEnabled` or `ScreenReaderEnabled` is true in an `a{sv}`.
#[cfg(feature = "accessibility")]
fn any_enabled(body: &mut Reader<'_>) -> Option<bool> {
    let mut entries = body.array(8)?;
    let mut any = false;
    while entries.more() {
        let name = entries.string()?;
        let signature = entries.signature()?;
        if signature == "b" {
            any |= entries.bool()? && matches!(name, "IsEnabled" | "ScreenReaderEnabled");
        } else {
            entries.skip(signature)?;
        }
    }
    Some(any)
}

fn write_dialog(w: &mut Writer, dialog: &Dialog, token: &str) {
    w.array(8, |w| {
        w.entry("handle_token", "s");
        w.string(token);
        w.entry("modal", "b");
        w.bool(true);
        w.entry("multiple", "b");
        w.bool(dialog.kind == DialogKind::OpenMany);
        w.entry("directory", "b");
        w.bool(dialog.kind == DialogKind::Folder);
        if !dialog.filters.is_empty() {
            w.entry("filters", "a(sa(us))");
            w.array(8, |w| {
                for (name, extensions) in &dialog.filters {
                    w.align(8);
                    w.string(name);
                    w.array(8, |w| {
                        for extension in extensions {
                            w.align(8);
                            w.u32(0);
                            w.string(&any_case(extension));
                        }
                    });
                }
            });
        }
        if dialog.kind == DialogKind::Save && !dialog.name.is_empty() {
            w.entry("current_name", "s");
            w.string(&dialog.name);
        }
        if let Some(folder) = &dialog.folder {
            use std::os::unix::ffi::OsStrExt;
            w.entry("current_folder", "ay");
            w.array(1, |w| {
                for &b in folder.as_os_str().as_bytes() {
                    w.byte(b);
                }
                w.byte(0);
            });
        }
    });
}

/// A pattern for an extension that also finds `PICTURE.PNG`.
fn any_case(extension: &str) -> String {
    let mut pattern = String::from("*.");
    for c in extension.chars() {
        if c.is_ascii_alphabetic() {
            pattern.extend(['[', c.to_ascii_lowercase(), c.to_ascii_uppercase(), ']']);
        } else {
            pattern.push(c);
        }
    }
    pattern
}

/// The answer of a dialog: a number that is 0 when files were chosen, and an `a{sv}` with them.
fn chosen_files(mut body: Reader<'_>) -> Option<Vec<PathBuf>> {
    if body.u32()? != 0 {
        return None;
    }
    let mut entries = body.array(8)?;
    while entries.more() {
        let name = entries.string()?;
        let signature = entries.signature()?;
        if name == "uris" && signature == "as" {
            let uris = strings(&mut entries)?;
            return Some(
                uris.iter()
                    .filter_map(|u| uri::path(u.as_bytes()))
                    .collect(),
            );
        }
        entries.skip(signature)?;
    }
    None
}

/// An array of strings.
fn strings<'a>(body: &mut Reader<'a>) -> Option<Vec<&'a str>> {
    let mut array = body.array(4)?;
    let mut strings = Vec::new();
    while !array.is_empty() {
        strings.push(array.string()?);
    }
    Some(strings)
}

/// Where the result of a dialog program goes.
#[derive(Clone)]
struct Done {
    request: RequestId,
    finished: Finished,
    wake: Arc<Wake>,
}

impl Done {
    fn finish(&self, files: Vec<PathBuf>) {
        if let Ok(mut finished) = self.finished.lock() {
            finished.push((self.request, files));
        }
        self.wake.nudge();
    }
}

/// A program of the desktop. What we were started with to get the focus isn't meant for it.
fn program(name: &str) -> Command {
    let mut command = Command::new(name);
    command
        .env_remove("XDG_ACTIVATION_TOKEN")
        .env_remove("DESKTOP_STARTUP_ID");
    command
}

/// Lets a dialog disappear when nobody waits for its answer any more.
#[cfg(target_os = "linux")]
fn ends_with_us(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: this only makes one call to the kernel, which is allowed between `fork` and `exec`.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong);
            Ok(())
        });
    }
}

#[cfg(not(target_os = "linux"))]
fn ends_with_us(_: &mut Command) {}

/// Starts another program and waits for its end on a thread, so that it doesn't stay around as a zombie. False when it doesn't exist.
fn start(mut command: Command, done: Option<Done>) -> bool {
    use std::os::unix::ffi::OsStringExt;
    let output = if done.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    command
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::null());
    let Ok(child) = command.spawn() else {
        return false;
    };
    std::thread::spawn(move || {
        let Ok(output) = child.wait_with_output() else {
            return;
        };
        if let Some(done) = done {
            let files = output
                .stdout
                .split(|&b| b == b'\n')
                .filter(|line| line.starts_with(b"/"))
                .map(|line| PathBuf::from(std::ffi::OsString::from_vec(line.to_vec())));
            done.finish(if output.status.success() {
                files.collect()
            } else {
                Vec::new()
            });
        }
    });
    true
}

/// The file or folder a dialog starts with.
fn start_path(dialog: &Dialog) -> PathBuf {
    let mut path = dialog.folder.clone().unwrap_or_default();
    // An empty last part makes it end with a slash, which means "inside".
    path.push(if dialog.kind == DialogKind::Save {
        dialog.name.as_str()
    } else {
        ""
    });
    path
}

fn zenity(dialog: &Dialog) -> Command {
    let mut command = program("zenity");
    command.args(["--file-selection", "--separator=\n"]);
    if !dialog.title.is_empty() {
        command.arg(format!("--title={}", dialog.title));
    }
    match dialog.kind {
        DialogKind::Open => {}
        DialogKind::OpenMany => drop(command.arg("--multiple")),
        DialogKind::Folder => drop(command.arg("--directory")),
        DialogKind::Save => drop(command.arg("--save")),
    }
    let path = start_path(dialog);
    if !path.as_os_str().is_empty() {
        let mut argument = std::ffi::OsString::from("--filename=");
        argument.push(path);
        command.arg(argument);
    }
    for (name, extensions) in &dialog.filters {
        let patterns: Vec<String> = extensions.iter().map(|e| any_case(e)).collect();
        command.arg(format!("--file-filter={name} | {}", patterns.join(" ")));
    }
    command
}

fn kdialog(dialog: &Dialog) -> Command {
    let mut command = program("kdialog");
    if !dialog.title.is_empty() {
        command.args(["--title", &dialog.title]);
    }
    command.arg(match dialog.kind {
        DialogKind::Open | DialogKind::OpenMany => "--getopenfilename",
        DialogKind::Folder => "--getexistingdirectory",
        DialogKind::Save => "--getsavefilename",
    });
    let path = start_path(dialog);
    command.arg(if path.as_os_str().is_empty() {
        std::ffi::OsStr::new(".")
    } else {
        path.as_os_str()
    });
    if dialog.kind != DialogKind::Folder && !dialog.filters.is_empty() {
        let filters: Vec<String> = dialog
            .filters
            .iter()
            .map(|(name, extensions)| {
                let patterns: Vec<String> = extensions.iter().map(|e| format!("*.{e}")).collect();
                format!("{name} ({})", patterns.join(" "))
            })
            .collect();
        command.arg(filters.join("\n"));
    }
    if dialog.kind == DialogKind::OpenMany {
        command.args(["--multiple", "--separate-output"]);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_find_both_cases() {
        assert_eq!(any_case("mp3"), "*.[mM][pP]3");
        assert_eq!(any_case("tar.gz"), "*.[tT][aA][rR].[gG][zZ]");
    }

    #[test]
    fn dialogs_start_in_the_right_place() {
        let mut dialog = Dialog {
            folder: Some("/home/a".into()),
            name: "b.txt".into(),
            ..Dialog::default()
        };
        assert_eq!(start_path(&dialog).to_str(), Some("/home/a/"));
        dialog.kind = DialogKind::Save;
        assert_eq!(start_path(&dialog).to_str(), Some("/home/a/b.txt"));
        dialog.folder = None;
        assert_eq!(start_path(&dialog).to_str(), Some("b.txt"));
    }
}
