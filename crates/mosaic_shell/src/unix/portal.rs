//! Services of the desktop on the session's message bus: preferences, file dialogs, opening addresses, and whether assistive programs are in use.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use super::bus::{Bus, DAEMON, Kind, Message, Reader, Writer};
use super::{Item, Wake, uri};
use crate::event::{Appearance, Drop, Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::{Dialog, DialogKind, WindowId};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
/// The type under which other programs offer files to those that may not open them otherwise. The content is a key.
pub(super) const FILE_TRANSFER: &str = "application/vnd.portal.filetransfer";
#[cfg(feature = "accessibility")]
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
#[cfg(feature = "accessibility")]
const A11Y: &str = "org.a11y.Bus";
#[cfg(feature = "accessibility")]
const A11Y_PATH: &str = "/org/a11y/bus";

/// How long the first picture may wait for the user's preferences, in milliseconds. The service answers in about one when it runs already; if it
/// doesn't, nobody waits for it.
const PATIENCE: f64 = 150.0;

/// Files that were dropped at a place in a window, but only as a key.
pub(super) struct Keyed {
    pub(super) window: WindowId,
    pub(super) position: Point,
    pub(super) key: String,
}

/// A call without an answer yet.
enum Pending {
    Settings,
    Dialog(RequestId, Dialog),
    /// Files that were dropped here.
    Files(WindowId, Point),
    #[cfg(feature = "accessibility")]
    A11yRunning,
    #[cfg(feature = "accessibility")]
    A11yStatus,
    #[cfg(feature = "accessibility")]
    A11yAddress,
}

type Finished = Arc<Mutex<Vec<(RequestId, Vec<PathBuf>)>>>;

/// The connection to the desktop's services. Without a message bus dialogs still work, through other programs.
pub(super) struct Portal {
    bus: Option<Bus>,
    pending: Vec<(u32, Pending)>,
    /// Dialogs that are open, by the path of their request.
    dialogs: Vec<(String, RequestId)>,
    wake: Arc<Wake>,
    finished: Finished,
    /// News about accessibility: the address of its bus, or none when it was switched off.
    #[cfg(feature = "accessibility")]
    pub(super) accessibility: Option<Option<String>>,
}

impl Portal {
    /// Connects, and reads the user's preferences.
    pub(super) fn connect(wake: Arc<Wake>, appearance: &mut Appearance) -> Self {
        let mut portal = Self {
            bus: Bus::session(),
            pending: Vec::new(),
            dialogs: Vec::new(),
            wake,
            finished: Finished::default(),
            #[cfg(feature = "accessibility")]
            accessibility: None,
        };
        let Some(bus) = &mut portal.bus else {
            return portal;
        };
        bus.listen(
            "type='signal',interface='org.freedesktop.portal.Settings',member='SettingChanged'",
        );
        #[cfg(feature = "accessibility")]
        {
            bus.listen("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.a11y.Bus'");
            bus.listen("type='signal',path='/org/a11y/bus',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged'");
            // Not asking the service itself, because that would start it.
            let call = has_owner(bus, A11Y);
            portal.pending.push((call, Pending::A11yRunning));
        }
        let owner = has_owner(bus, PORTAL);
        let running = bus
            .answer(owner, PATIENCE)
            .and_then(|m| m.body().bool())
            .unwrap_or(false);
        let call = bus.call(PORTAL, PORTAL_PATH, SETTINGS, "ReadAll", "as", |w| {
            w.array(4, |w| {
                w.string("org.freedesktop.appearance");
                w.string("org.gnome.desktop.interface");
            });
        });
        let answer = if running {
            bus.answer(call, PATIENCE)
        } else {
            None
        };
        match answer {
            Some(answer) => drop(read_settings(&answer, appearance)),
            None => portal.pending.push((call, Pending::Settings)),
        }
        portal
    }

    pub(super) fn descriptor(&self) -> i32 {
        self.bus.as_ref().map_or(-1, Bus::descriptor)
    }

    pub(super) fn wants_to_write(&self) -> bool {
        self.bus.as_ref().is_some_and(Bus::wants_to_write)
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
        let Some(bus) = &mut self.bus else { return };
        let alive = bus.exchange();
        while let Some(message) = self.bus.as_mut().and_then(Bus::next) {
            self.handle(&message, appearance, queue);
        }
        if !alive {
            self.bus = None;
            for (_, request) in self.dialogs.drain(..) {
                queue.push_back(Item::Notice(Notice::Dialog(request, Vec::new())));
            }
        }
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
                if message.is_signal(SETTINGS, "SettingChanged") {
                    let mut body = message.body();
                    if setting_changed(&mut body, appearance).unwrap_or(false) {
                        queue.push_back(Item::Notice(Notice::Appearance));
                    }
                } else if message.is_signal("org.freedesktop.portal.Request", "Response") {
                    if let Some(i) = self.dialogs.iter().position(|d| d.0 == message.path) {
                        let (_, request) = self.dialogs.swap_remove(i);
                        let files = chosen_files(message.body()).unwrap_or_default();
                        queue.push_back(Item::Notice(Notice::Dialog(request, files)));
                    }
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
            Pending::Settings => {
                if ok && read_settings(answer, appearance) {
                    queue.push_back(Item::Notice(Notice::Appearance));
                }
            }
            Pending::Dialog(request, dialog) => {
                if ok {
                    // Very old services choose the path themselves.
                    if let Some(path) = answer.body().string()
                        && let Some(open) = self.dialogs.iter_mut().find(|d| d.1 == request)
                    {
                        path.clone_into(&mut open.0);
                    }
                } else {
                    self.dialogs.retain(|d| d.1 != request);
                    self.dialog_program(request, dialog);
                }
            }
            Pending::Files(window, position) => {
                let files = ok.then(|| strings(&mut answer.body())).flatten();
                let files: Vec<_> = files.into_iter().flatten().map(PathBuf::from).collect();
                let drop = if files.is_empty() {
                    Drop::Left
                } else {
                    Drop::Dropped {
                        position,
                        files,
                        text: None,
                    }
                };
                queue.push_back(Item::Event(window, Event::Drop(drop)));
            }
            #[cfg(feature = "accessibility")]
            Pending::A11yRunning => {
                if ok && answer.body().bool() == Some(true) {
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
            let mut command = Command::new("xdg-open");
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
        self.pending.push((call, Pending::Files(window, position)));
    }

    /// Opens a file dialog. `parent` names the window it belongs to, in the form that portals define.
    pub(super) fn open_dialog(&mut self, parent: &str, request: RequestId, dialog: Dialog) {
        let Some(bus) = &mut self.bus else {
            self.dialog_program(request, dialog);
            return;
        };
        bus.listen("type='signal',interface='org.freedesktop.portal.Request',member='Response'");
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
        self.pending.push((call, Pending::Dialog(request, dialog)));
    }

    /// Without a portal: GNOME's or KDE's program for dialogs.
    fn dialog_program(&mut self, request: RequestId, dialog: Dialog) {
        let done = Done {
            request,
            finished: self.finished.clone(),
            wake: self.wake.clone(),
        };
        if !start(zenity(&dialog), Some(done.clone()))
            && !start(kdialog(&dialog), Some(done.clone()))
        {
            done.finish(Vec::new());
        }
    }

    #[cfg(feature = "accessibility")]
    fn accessibility_signal(&mut self, message: &Message) {
        if message.is_signal(DAEMON, "NameOwnerChanged") {
            let mut body = message.body();
            let (name, _, owner) = (body.string(), body.string(), body.string());
            if name == Some(A11Y) {
                if owner.is_some_and(|o| !o.is_empty()) {
                    self.ask_accessibility();
                } else {
                    self.accessibility_enabled(false);
                }
            }
        } else if message.path == A11Y_PATH && message.is_signal(PROPERTIES, "PropertiesChanged") {
            self.ask_accessibility();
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

fn has_owner(bus: &mut Bus, name: &str) -> u32 {
    let path = "/org/freedesktop/DBus";
    bus.call(DAEMON, path, DAEMON, "NameHasOwner", "s", |w| {
        w.string(name)
    })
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

/// Reads an `a{sa{sv}}` of preferences. True when one that matters changed.
fn read_settings(answer: &Message, appearance: &mut Appearance) -> bool {
    let mut read = || {
        let mut changed = false;
        let mut body = answer.body();
        let mut groups = body.array(8)?;
        while groups.more() {
            let group = groups.string()?;
            let mut entries = groups.array(8)?;
            while entries.more() {
                let name = entries.string()?;
                changed |= setting(group, name, &mut entries, appearance)?;
            }
        }
        Some(changed)
    };
    read().unwrap_or(false)
}

fn setting_changed(body: &mut Reader<'_>, appearance: &mut Appearance) -> Option<bool> {
    let (group, name) = (body.string()?, body.string()?);
    setting(group, name, body, appearance)
}

/// Reads one preference, a variant. True when it matters and changed.
fn setting(
    group: &str,
    name: &str,
    value: &mut Reader<'_>,
    appearance: &mut Appearance,
) -> Option<bool> {
    let signature = value.signature()?;
    // An older method wraps the value twice.
    let signature = if signature == "v" {
        value.signature()?
    } else {
        signature
    };
    let before = appearance.clone();
    match (group, name, signature) {
        ("org.freedesktop.appearance", "color-scheme", "u") => appearance.dark = value.u32()? == 1,
        ("org.freedesktop.appearance", "contrast", "u") => {
            appearance.high_contrast = value.u32()? == 1;
        }
        ("org.freedesktop.appearance", "reduced-motion", "u") => {
            appearance.reduced_motion = value.u32()? == 1;
        }
        ("org.gnome.desktop.interface", "enable-animations", "b") => {
            appearance.reduced_motion = !value.bool()?;
        }
        _ => value.skip(signature)?,
    }
    Some(*appearance != before)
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
    let mut command = Command::new("zenity");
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
    let mut command = Command::new("kdialog");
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
