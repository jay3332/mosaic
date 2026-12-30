//! Fetching the files of a list, from a server with the `curl` program or from a folder.
//!
//! Every system comes with `curl`, or has it nearly always, and it knows the proxies and certificates of the machine. What a server sends
//! isn't trusted: it has a limit in size and time, and an answer that leads elsewhere isn't followed.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::Problem;
use super::files;
use super::manifest::{has_password, is_address};
use super::process::{self, Ended, Limits};
use super::tree::{brief, show};

type Get<T> = Result<T, Problem>;

/// How long a server may say next to nothing. Tests don't wait that long.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 4 } else { 30 });
/// How long a file may take: twice that, and as long as it takes with so many bytes in a second, but not longer than this.
const SLOWEST: u64 = 50 << 10;
const LONGEST: Duration = Duration::from_secs(15 * 60);
/// What `curl` needs, with what it has read of an answer.
const MOST_MEMORY: u64 = 512 << 20;
/// Written behind everything else on the error output of `curl`, with the status and where the answer leads.
const MARK: &str = "mosaic-status:";

// What to do about a problem, as a sentence without a point.

pub(crate) const LATER: &str = "Try it again in some minutes. If it stays like this, tell whoever looks after the list that `MOSAIC_PACKAGES` names";
pub(crate) const LOOK: &str =
    "Look at the address in `MOSAIC_PACKAGES`, and whether there is a network";
const MOVED: &str =
    "Ask whoever looks after the list for its new address, and name that in `MOSAIC_PACKAGES`";

/// Where the files of a list are.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Host {
    /// An address, without a `/` at the end.
    Server(String),
    Folder(PathBuf),
}

impl Host {
    /// The server at an address. Only one on this computer may speak `http`, because anybody on the way could change what it says.
    pub fn server(address: &str) -> Option<Self> {
        let address = address.trim_end_matches('/');
        let is_plain = address.bytes().all(|byte| byte.is_ascii_graphic());
        let is_whole = !address.contains(['?', '#', '"', '\\']);
        let is_good = match address.split_once("://")? {
            ("https", _) => is_address(address) && !has_password(address),
            ("http", rest) => is_here(rest.split('/').next().unwrap_or_default()),
            _ => false,
        };
        (is_plain && is_whole && is_good).then(|| Self::Server(address.to_owned()))
    }

    /// A file, or nothing if it isn't there.
    pub fn get(&self, path: &str, most: u64) -> Get<Option<Vec<u8>>> {
        match self {
            Self::Folder(folder) => {
                let place = folder.join(path);
                files::read(&place, most).map_err(|why| Problem::Cache(place, why))
            }
            Self::Server(address) => {
                fetch(&|| Command::new("curl"), &format!("{address}/{path}"), most)
            }
        }
    }
}

/// Whether the name of a computer is that of this one, perhaps with a port.
fn is_here(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => name,
        _ => host,
    };
    ["127.0.0.1", "[::1]", "localhost"].contains(&name)
}

/// `curl` begins a call of the program, and tests have others.
pub(crate) fn fetch(curl: &dyn Fn() -> Command, address: &str, most: u64) -> Get<Option<Vec<u8>>> {
    // An archive is packed already. Some servers say so of it, and `curl` would unpack it.
    let is_text = address.ends_with(".json");
    let mut ended = ask(curl(), address, most, is_text)?;
    // Some that come with Windows can't unpack anything, and stop before they ask.
    if is_text && String::from_utf8_lossy(&ended.errors).starts_with("curl: option --compressed") {
        ended = ask(curl(), address, most, false)?;
    }
    read(address, most, ended)
}

/// `is_packed`: the server may pack the answer. It is unpacked again here, and what comes out is what the limit counts.
fn ask(mut command: Command, address: &str, most: u64, is_packed: bool) -> Get<Ended> {
    let is_own = address.starts_with("http://");
    // Not what the person has set for typing it: this has to come first.
    command.args([
        "--disable",
        "--silent",
        "--show-error",
        "--globoff",
        "--fail",
    ]);
    command.args(["--proto", if is_own { "=http" } else { "=https" }]);
    if is_own {
        command.args(["--noproxy", "*"]);
    }
    if is_packed {
        command.arg("--compressed");
    }
    command.args(["--connect-timeout", "20"]);
    // A server that says nothing more is given up long before the end.
    let patience = PATIENCE.as_secs().to_string();
    command.args(["--speed-limit", "100", "--speed-time", &patience]);
    let time = LONGEST.min(PATIENCE * 2 + Duration::from_secs(most / SLOWEST));
    command.args(["--max-time", &time.as_secs().to_string()]);
    command.args(["--max-filesize", &most.to_string()]);
    let mark = format!("%{{stderr}}\\n{MARK}%{{http_code}} %{{redirect_url}}\\n");
    command.args(["--write-out", &mark, "--url", address]);
    let limits = Limits {
        // `curl` says more about it, so it has the first word.
        time: time + PATIENCE,
        memory: MOST_MEMORY,
        folder: None,
    };
    let ended = process::run(command.stdin(Stdio::null()), &limits, most);
    ended.map_err(|why| match why {
        Problem::NoGit => {
            let why = "needs the program `curl`, which isn't installed";
            problem(address, why, "Install it")
        }
        Problem::Git(why) => problem(address, &format!("can't be asked: {why}"), LATER),
        Problem::Refused(why) => problem(address, &format!("can't be used: {why}"), LATER),
        other => other,
    })
}

/// The file in an answer, or what is wrong with it.
fn read(address: &str, most: u64, ended: Ended) -> Get<Option<Vec<u8>>> {
    let told = String::from_utf8_lossy(&ended.errors);
    let status = told.lines().find_map(|line| line.strip_prefix(MARK));
    let status = status.unwrap_or_default().split_once(' ');
    match status.unwrap_or_default() {
        ("404" | "410", _) => return Ok(None),
        (_, leads) if !leads.is_empty() => {
            let why = format!("leads to {}, which isn't followed", show(leads));
            return Err(problem(address, &why, MOVED));
        }
        // Without an answer it is `000`, and `curl` says more.
        ("000" | "" | "200", _) => {}
        (status, _) => {
            let why = format!("has the answer {status} and no file");
            return Err(problem(address, &why, LATER));
        }
    }
    if ended.output.len() as u64 > most {
        return Err(too_much(address, most));
    }
    if ended.is_success {
        return Ok(Some(ended.output));
    }
    // `curl: (18) end of response with 5 bytes missing`
    let mut lines = told.lines().filter_map(|line| line.strip_prefix("curl: "));
    let line = lines.next().unwrap_or("it stopped without a message");
    let (number, why) = line.split_once(") ").unwrap_or(("", line));
    Err(match number {
        "(63" => too_much(address, most),
        "(28" => problem(address, "is too slow", LATER),
        // No such name, and nobody there.
        "(6" | "(7" => problem(address, &format!("can't be reached: {why}"), LOOK),
        _ => problem(address, &format!("can't be read: {why}"), LATER),
    })
}

fn too_much(address: &str, most: u64) -> Problem {
    let most = match most >> 20 {
        0 => format!("{most} bytes"),
        most => format!("{most} MB"),
    };
    problem(address, &format!("sends more than {most}"), LATER)
}

/// What is wrong with a file, and what to do about it.
fn problem(address: &str, why: &str, advice: &str) -> Problem {
    let why = brief(&format!("`{address}` {why}"));
    Problem::Files(format!("{why}. {advice}"))
}
