//! The only part that knows the system, and the only one with `unsafe`.

#[cfg(unix)]
use std::io::Write;
#[cfg(unix)]
use std::process::{Command, Stdio};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::{Terminal, Wake, is_in_front, nudge, restore, utc_offset};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{Terminal, Wake, is_in_front, nudge, restore, utc_offset};

/// Why waiting ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Woken {
    /// Something can be read.
    pub input: bool,
    /// The size may be different.
    pub resized: bool,
    /// Someone wants the program to stop until it is continued.
    pub suspend: bool,
    /// It was continued, after nobody asked before stopping it.
    pub resumed: bool,
    /// It has to end, because of a signal with this number.
    pub ended: Option<i32>,
    /// A [`Wake`] was used.
    pub woken: bool,
}

/// The size of a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Size {
    pub columns: i32,
    pub rows: i32,
    /// Pixels of a cell, if the system knows.
    pub cell: Option<(u32, u32)>,
}

pub(crate) fn var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn has(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

/// Whether the program runs on the computer that the person sits at, as far as one can tell.
pub(crate) fn is_here() -> bool {
    !has("SSH_CONNECTION") && !has("SSH_CLIENT") && !has("SSH_TTY")
}

/// Programs that know the clipboard: the name and what it needs, to write to it and to read it.
#[cfg(unix)]
type Tool = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

#[cfg(unix)]
fn clipboard_tools() -> Vec<Tool> {
    let mut out: Vec<Tool> = Vec::new();
    if is_here() {
        if cfg!(target_os = "macos") {
            out.push(("pbcopy", &[], &[]));
        } else {
            if has("WAYLAND_DISPLAY") {
                out.push(("wl-copy", &[], &["--no-newline"]));
            }
            if has("DISPLAY") {
                out.push((
                    "xclip",
                    &["-selection", "clipboard"],
                    &["-selection", "clipboard", "-o"],
                ));
                out.push(("xsel", &["-ib"], &["-ob"]));
            }
        }
    }
    if has("TMUX") {
        // It doesn't pass on what programs send it, unless it is told to.
        out.push(("tmux", &["load-buffer", "-w", "-"], &["save-buffer", "-"]));
    }
    out
}

#[cfg(unix)]
fn command(name: &str) -> Command {
    let mut command = Command::new(name);
    command.stderr(Stdio::null());
    if cfg!(target_os = "macos") {
        // Without any locale, `pbcopy` and `pbpaste` take text for that of a Mac from before 2001.
        command.env("LC_ALL", "en_US.UTF-8");
    }
    command
}

/// Lets programs of the system put text on the clipboard.
#[cfg(unix)]
pub(crate) fn write_clipboard(text: &str) {
    let tools = clipboard_tools();
    if tools.is_empty() {
        return;
    }
    let text = text.to_owned();
    std::thread::spawn(move || {
        for (name, write, _) in tools {
            let started = command(name)
                .args(write)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn();
            let Ok(mut child) = started else { continue };
            let written = child
                .stdin
                .take()
                .is_some_and(|mut to| to.write_all(text.as_bytes()).is_ok());
            if written && child.wait().is_ok_and(|status| status.success()) {
                return;
            }
        }
    });
}

/// Lets programs of the system read the clipboard, and calls back from another thread. False if there are none.
#[cfg(unix)]
pub(crate) fn read_clipboard(then: impl FnOnce(Option<String>) + Send + 'static) -> bool {
    let tools = clipboard_tools();
    if tools.is_empty() {
        return false;
    }
    std::thread::spawn(move || {
        let text = tools.into_iter().find_map(|(name, _, read)| {
            let name = match name {
                "pbcopy" => "pbpaste",
                "wl-copy" => "wl-paste",
                name => name,
            };
            let out = command(name)
                .args(read)
                .stdin(Stdio::null())
                .output()
                .ok()?;
            let text = out.status.success().then_some(out.stdout)?;
            String::from_utf8(text).ok()
        });
        then(text);
    });
    true
}

/// Opens an address in the program that the person prefers for it. False if there is none.
#[cfg(unix)]
pub(crate) fn open_url(url: &str) -> bool {
    let name = if cfg!(target_os = "macos") {
        "open"
    } else if is_here() && (has("DISPLAY") || has("WAYLAND_DISPLAY")) {
        "xdg-open"
    } else {
        return false;
    };
    let started = command(name)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn();
    let Ok(mut child) = started else {
        return false;
    };
    // Otherwise it stays around as a zombie.
    std::thread::spawn(move || child.wait());
    true
}
#[cfg(windows)]
pub(crate) use windows::{open_url, read_clipboard, write_clipboard};
