//! A list as files: made from repositories, and read from a folder and from a server that may be anybody's.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, mem, thread};

use super::changes::texts;
use super::stores::Folder;
use crate::archive::gzip;
use crate::lock::LockedVersion;
use crate::publish::{Job, Published, day_of};
use crate::site::{MOST_JSON, Release, Releases, State, hash_of, read_list, write_list};
use crate::web::{Host, fetch};
use crate::{Files, List, Listed, Place, Problem, Resolver, Store, Version};

const V1: Version = Version::new(1, 0, 0);
const V2: Version = Version::new(2, 0, 0);

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

impl Folder {
    /// Commits a version of a package, which needs others.
    fn tagged(&self, name: &str, version: &str, needs: &[&str]) {
        let mut text = format!("name = \"{name}\"\nversion = \"{version}\"\n\n[dependencies]\n");
        for other in needs {
            let url = self.url(other);
            text += &format!("{other} = {{ git = \"{url}\", version = \"1.0.0\" }}\n");
        }
        self.write(&format!("{name}/mosaic.toml"), &text);
        self.write(
            &format!("{name}/src/{name}.mos"),
            &format!("// {version}\n"),
        );
        self.commit(name, &[&format!("v{version}")]);
    }

    /// Puts a package into the list, with the repository of another folder.
    fn propose(&self, name: &str, repository: &str, more: &str) {
        let url = self.url(repository);
        let text = format!("about = \"About {name}\"\ngit = \"{url}\"\n{more}");
        self.write(&format!("list/packages/{name}.toml"), &text);
    }

    fn publish(&self) -> Published {
        self.publish_if(&|_, _| Ok(()))
    }

    fn publish_if(
        &self,
        check: &(dyn Fn(&Listed, Version) -> Result<(), String> + Sync),
    ) -> Published {
        let job = Job {
            list: &self.at("list"),
            files: &self.at("files"),
            cache: &self.at("job"),
            day: "2026-05-15",
            others: true,
            check,
        };
        job.run().unwrap()
    }

    /// All files for the server, by their paths.
    fn made(&self) -> BTreeMap<String, Vec<u8>> {
        let mut made = BTreeMap::new();
        for entry in fs::read_dir(self.at("files")).unwrap() {
            let place = entry.unwrap().path();
            let name = place.file_name().unwrap().to_str().unwrap().to_owned();
            if place.is_file() {
                made.insert(name, fs::read(place).unwrap());
                continue;
            }
            for entry in fs::read_dir(&place).unwrap() {
                let place = entry.unwrap().path();
                let file = place.file_name().unwrap().to_str().unwrap();
                made.insert(format!("{name}/{file}"), fs::read(&place).unwrap());
            }
        }
        made
    }

    /// A cache in which nothing is yet, with a list at a place.
    fn with_list(&self, place: &str) -> Store {
        let _ = fs::remove_dir_all(self.at("cache"));
        Store {
            files: Some(place.to_owned()),
            ..self.store()
        }
    }

    /// `charts` with two versions, of which the second one needs `colors`.
    fn two() -> Self {
        let folder = Self::new("served");
        folder.tagged("colors", "1.0.0", &[]);
        folder.tagged("charts", "1.0.0", &[]);
        folder.tagged("charts", "2.0.0", &["colors"]);
        folder.propose(
            "charts",
            "charts",
            "words = [\"plot\"]\nlicense = \"MIT\"\n",
        );
        folder.propose("colors", "colors", "");
        folder
    }
}

/// What a server answers.
type Answers = BTreeMap<String, Vec<u8>>;
/// What a server was asked for, in this order.
type Asked = Arc<Mutex<Vec<String>>>;

fn fine(body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

/// Reads what somebody asks for, up to the end. Gives the path.
fn read_question(stream: &mut TcpStream) -> io::Result<String> {
    let head = read_head(stream)?;
    let path = head.split(' ').nth(1).unwrap();
    Ok(path.trim_start_matches('/').to_owned())
}

fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    let (mut head, mut part) = (Vec::<u8>::new(), [0; 1024]);
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut part)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            count => head.extend(&part[..count]),
        }
    }
    Ok(String::from_utf8(head).unwrap())
}

/// A server that does the same with everybody, as long as the test runs. Gives its address.
fn listen(answer: impl Fn(&mut TcpStream) -> io::Result<()> + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            // Who has enough doesn't wait for the end.
            let _ = answer(&mut stream);
        }
    });
    address
}

/// A server that gives out what stands in a table. Gives its address, the table, and what it was asked for.
fn serve(answers: Answers) -> (String, Arc<Mutex<Answers>>, Asked) {
    let (answers, asked) = (Arc::new(Mutex::new(answers)), Arc::default());
    let shared: (_, Asked) = (Arc::clone(&answers), Arc::clone(&asked));
    let address = listen(move |stream| {
        let path = read_question(stream)?;
        let answer = shared.0.lock().unwrap().get(&path).cloned();
        shared.1.lock().unwrap().push(path);
        let missing = b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\nno".to_vec();
        stream.write_all(&answer.unwrap_or(missing))
    });
    (address, answers, asked)
}

fn serve_files(files: &BTreeMap<String, Vec<u8>>) -> (String, Arc<Mutex<Answers>>, Asked) {
    let answers = files
        .iter()
        .map(|(path, bytes)| (path.clone(), fine(bytes)));
    serve(answers.collect())
}

fn told(published: &Published) -> Vec<String> {
    let told = published.told.iter();
    told.map(|(name, version, why)| match version {
        Some(version) => format!("{name} {version}: {why}"),
        None => format!("{name}: {why}"),
    })
    .collect()
}

#[test]
fn what_is_there_stays() {
    let folder = Folder::two();
    let first = folder.publish();
    assert_eq!(first.number, Some(1));
    let expected = [("charts", V1), ("charts", V2), ("colors", V1)];
    let expected = expected.map(|(name, version)| (name.to_owned(), version));
    assert_eq!(first.added, expected);
    assert!(first.told.is_empty() && first.mistakes.is_empty());
    let before = folder.made();
    let paths: Vec<&str> = before.keys().map(String::as_str).collect();
    let expected = [
        "charts/1.0.0.tar.gz",
        "charts/2.0.0.tar.gz",
        "charts/versions.json",
        "colors/1.0.0.tar.gz",
        "colors/versions.json",
        "list.json",
        "state.json",
    ];
    assert_eq!(paths, expected);

    // Nothing is new, on another day, too.
    let nothing = folder.publish();
    assert_eq!(nothing, Published::default());
    assert_eq!(folder.made(), before);

    // A tag that moves changes nothing, and a new version adds a line.
    folder.write("charts/src/charts.mos", "// other\n");
    folder.commit("charts", &["v1.0.0"]);
    folder.tagged("charts", "2.1.0", &[]);
    let second = folder.publish();
    assert_eq!(second.added, [("charts".to_owned(), v("2.1.0"))]);
    assert_eq!(
        told(&second),
        ["charts 1.0.0: its tag names another commit now, and the version stays as it was"]
    );
    let after = folder.made();
    let different: Vec<&str> = after
        .iter()
        .filter(|(path, bytes)| before.get(*path) != Some(*bytes))
        .map(|(path, _)| &**path)
        .collect();
    let expected = [
        "charts/2.1.0.tar.gz",
        "charts/versions.json",
        "list.json",
        "state.json",
    ];
    assert_eq!(different, expected);
    let lines = |files: &BTreeMap<String, Vec<u8>>| -> Vec<String> {
        let text = String::from_utf8(files["charts/versions.json"].clone()).unwrap();
        text.lines().map(str::to_owned).collect()
    };
    let (old, mut new) = (lines(&before), lines(&after));
    assert!(new.remove(1).starts_with("{\"version\":\"2.1.0\","));
    assert_eq!(new, old);
}

/// Whoever is stopped has written an archive or a line that no state names.
#[test]
fn stopped_in_the_middle() {
    let folder = Folder::two();
    folder.publish();
    let whole = folder.made();
    fs::remove_file(folder.at("files/state.json")).unwrap();
    fs::remove_file(folder.at("files/list.json")).unwrap();
    fs::remove_file(folder.at("files/colors/versions.json")).unwrap();
    assert_eq!(folder.publish().number, Some(1));
    assert_eq!(folder.made(), whole);
}

/// Somebody has written into the files, or a later Mosaic has, and what this one doesn't know would be lost.
#[test]
fn files_of_somebody_else() {
    let folder = Folder::two();
    folder.publish();
    for path in ["files/charts/versions.json", "files/list.json"] {
        let text = fs::read_to_string(folder.at(path)).unwrap();
        fs::write(folder.at(path), text.replacen("[\n{", "[\n{\"more\":1,", 1)).unwrap();
        let job = Job {
            list: &folder.at("list"),
            files: &folder.at("files"),
            cache: &folder.at("job"),
            day: "2026-05-15",
            others: true,
            check: &|_, _| Ok(()),
        };
        let why = job.run().unwrap_err().to_string();
        assert!(why.contains("it isn't as this command writes it"), "{why}");
        fs::write(folder.at(path), text).unwrap();
    }
}

#[test]
fn versions_that_are_not_taken() {
    let folder = Folder::two();
    folder.tagged("stranger", "1.0.0", &[]);
    // Not in the list.
    folder.tagged("maps", "1.0.0", &["stranger"]);
    folder.propose("maps", "maps", "");
    folder.tagged("other", "1.0.0", &[]);
    folder.propose("sounds", "other", "");
    folder.tagged("late", "1.0.0", &[]);
    folder.commit("late", &["v1.1.0"]);
    folder.propose("late", "late", "");
    folder.propose("nowhere", "nowhere", "");
    let published = folder.publish_if(&|package, version| match (&*package.name, version) {
        ("charts", V2) => Err("`mosaic check` finds something".into()),
        _ => Ok(()),
    });
    let names: Vec<String> = published
        .added
        .iter()
        .map(|(name, version)| format!("{name} {version}"))
        .collect();
    assert_eq!(names, ["charts 1.0.0", "colors 1.0.0", "late 1.0.0"]);
    let told = told(&published);
    for (told, expected) in told.iter().zip([
        "charts 2.0.0: it can't be used: `mosaic check` finds something",
        "late 1.1.0: it can't be used: its `mosaic.toml` has the version 1.0.0",
        "maps 1.0.0: it can't be used: it needs `stranger`, which isn't in the list",
        "nowhere: its repository can't be asked: `git` says: ",
        "sounds 1.0.0: it can't be used: its `mosaic.toml` calls it `other`",
    ]) {
        assert!(told.starts_with(expected), "{told}");
    }
    assert_eq!(told.len(), 5);
    let list = List::read(&folder.at("files")).unwrap();
    let names: Vec<&str> = list.packages.iter().map(|one| &*one.name).collect();
    assert_eq!(names, ["charts", "colors", "late"]);
}

#[test]
fn a_name_belongs_to_somebody() {
    let folder = Folder::two();
    folder.publish();
    // Who was there first keeps the name, and two new ones that look alike both wait.
    folder.tagged("co_lors", "1.0.0", &[]);
    folder.propose("co_lors", "co_lors", "");
    folder.tagged("tool", "1.0.0", &[]);
    folder.propose("tool", "tool", "");
    folder.tagged("t00l", "1.0.0", &[]);
    folder.propose("t00l", "t00l", "");
    folder.propose("graphs", "charts", "");
    let published = folder.publish();
    assert_eq!(published.added, []);
    assert_eq!(
        told(&published),
        [
            "co_lors: its name looks like `colors`, which is taken",
            "graphs: its repository is the one of `charts`",
            "t00l: it has to wait until its file is right",
            "tool: it has to wait until its file is right",
        ]
    );
    assert_eq!(published.mistakes.len(), 6);
    assert_eq!(published.number, None);
    for name in ["co_lors", "graphs", "t00l", "tool"] {
        fs::remove_file(folder.at(&format!("list/packages/{name}.toml"))).unwrap();
    }

    // Given to somebody else: only what `mosaic update` doesn't choose by itself.
    folder.git("charts", &["clone", "--quiet", ".", "../new"], b"");
    for version in ["1.5.0", "2.5.0", "3.0.0"] {
        let text = format!("name = \"charts\"\nversion = \"{version}\"\n");
        folder.write("new/mosaic.toml", &text);
        folder.commit("new", &[&format!("v{version}")]);
    }
    folder.propose("charts", "new", "");
    let published = folder.publish();
    assert_eq!(published.added, [("charts".to_owned(), v("3.0.0"))]);
    assert_eq!(folder.publish(), Published::default());
    // Gone from the list, but still there for those who use it.
    fs::remove_file(folder.at("list/packages/charts.toml")).unwrap();
    let before = folder.made();
    assert_eq!(folder.publish(), Published::default());
    assert_eq!(folder.made(), before);
}

/// With the keys of whoever runs this, a list could make a private repository public.
#[test]
fn only_what_everybody_can_read() {
    let folder = Folder::two();
    let job = Job {
        list: &folder.at("list"),
        files: &folder.at("files"),
        cache: &folder.at("job"),
        day: "2026-05-15",
        others: false,
        check: &|_, _| Ok(()),
    };
    let published = job.run().unwrap();
    assert_eq!(published.added, []);
    assert_eq!(published.told.len(), 2);
    assert!(told(&published)[0].contains("only repositories at an `https://` address"));
}

fn get(store: &Store, url: &str, version: Version) -> Result<Files, Problem> {
    store.get(url, &[(version, None)]).remove(0)
}

#[test]
fn the_same_files_without_the_repository() {
    let folder = Folder::two();
    folder.publish();
    let url = folder.url("charts");
    let from_git = folder.get("charts", "2.0.0").unwrap();
    fs::rename(folder.at("charts"), folder.at("gone")).unwrap();
    let (address, _, asked) = serve_files(&folder.made());
    let place = folder.at("files").to_string_lossy().into_owned();
    for place in [&address, &format!("{address}/"), &place] {
        let store = folder.with_list(place);
        // `.git` and `/` at the end are the same repository.
        let files = get(&store, &format!("{url}.git/"), V2).unwrap();
        assert_eq!(
            (&files.commit, &files.hash),
            (&from_git.commit, &from_git.hash)
        );
        assert!(files.folder.join("src/charts.mos").is_file());
        assert_eq!(store.versions(&url), Ok(vec![V1, V2]));
        let names: Vec<String> = store
            .list(place)
            .unwrap()
            .packages
            .into_iter()
            .map(|one| {
                let version = one.version.unwrap();
                format!("{} {version} {:?} {:?}", one.name, one.words, one.license)
            })
            .collect();
        assert_eq!(
            names,
            [
                "charts 2.0.0 [\"plot\"] Some(\"MIT\")",
                "colors 1.0.0 [] None"
            ]
        );
        // With an entry in `mosaic.lock`, and one that nobody has.
        let one = get(&store, &url, V1).unwrap();
        let mut locked = LockedVersion {
            git: url.clone(),
            version: V1,
            commit: one.commit.clone(),
            hash: one.hash.clone(),
        };
        let store = folder.with_list(place);
        assert_eq!(store.get(&url, &[(V1, Some(&locked))]), [Ok(one)]);
        locked.hash = from_git.hash.clone();
        let store = folder.with_list(place);
        assert!(store.get(&url, &[(V1, Some(&locked))])[0].is_err());
    }
    // Everything is there now, so nobody is asked.
    let store = folder.with_list(&address);
    get(&store, &url, V2).unwrap();
    let count = asked.lock().unwrap().len();
    get(&store, &url, V2).unwrap();
    let offline = Store {
        offline: true,
        ..store
    };
    get(&offline, &url, V2).unwrap();
    assert_eq!(asked.lock().unwrap().len(), count);
}

#[test]
fn a_withdrawn_version() {
    let folder = Folder::two();
    folder.publish();
    folder.propose(
        "charts",
        "charts",
        "[withdrawn]\n\"2.0.0\" = \"loses data\"\n\"7.0.0\" = \"x\"\n",
    );
    let published = folder.publish();
    assert_eq!(published.withdrawn, [("charts".to_owned(), V2)]);
    assert_eq!(
        told(&published),
        ["charts 7.0.0: it is withdrawn, but isn't there"]
    );
    let store = folder.with_list(&folder.at("files").to_string_lossy());
    let url = folder.url("charts");
    assert_eq!(store.versions(&url), Ok(vec![V1]));
    let why = store.withdrawn(&url, |version| version.major == 2);
    assert_eq!(
        why.as_deref(),
        Some("version 2.0.0 was withdrawn: loses data")
    );
    // Whoever has it goes on.
    get(&store, &url, V2).unwrap();
}

/// Nothing wrong from a server is ever used: the repository is asked instead, and without one there is an error that says why.
#[test]
fn a_server_that_lies() {
    let folder = Folder::two();
    folder.publish();
    let made = folder.made();
    let url = folder.url("charts");
    let whole = fine(&made["charts/2.0.0.tar.gz"]);
    let other = fine(&made["charts/1.0.0.tar.gz"]);
    let elsewhere = |to: &str| {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into_bytes()
    };
    let text = |path: &str| String::from_utf8(made[path].clone()).unwrap();
    let versions = text("charts/versions.json");
    let state = text("state.json");
    let endless = [
        b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec(),
        vec![b' '; 1 << 20],
    ]
    .concat();
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        (
            "charts/2.0.0.tar.gz",
            whole[..whole.len() - 7].to_vec(),
            "can't be read",
        ),
        (
            "charts/2.0.0.tar.gz",
            fine(&made["charts/2.0.0.tar.gz"][..99]),
            "or only a part of it",
        ),
        ("charts/2.0.0.tar.gz", other, "names, or only a part of it"),
        ("charts/2.0.0.tar.gz", endless, "sends more than"),
        (
            "charts/2.0.0.tar.gz",
            elsewhere("http://127.0.0.1:1/x"),
            "leads to `http://127.0.0.1:1/x`, which isn't followed",
        ),
        (
            "charts/2.0.0.tar.gz",
            elsewhere("file:///etc/passwd"),
            "which isn't followed",
        ),
        (
            "charts/2.0.0.tar.gz",
            b"HTTP/1.1 500 No\r\nConnection: close\r\n\r\n".to_vec(),
            "has the answer 500",
        ),
        ("charts/2.0.0.tar.gz", b"hello".to_vec(), "can't be read"),
        (
            "charts/versions.json",
            fine(versions.replace("2.0.0", "2.0.1").as_bytes()),
            "isn't the one that `state.json` names",
        ),
        (
            "charts/versions.json",
            fine(b""),
            "isn't the one that `state.json` names",
        ),
        (
            "list.json",
            fine(&made["state.json"]),
            "isn't the one that `state.json` names",
        ),
        (
            "state.json",
            fine(&made["state.json"][..80]),
            "it isn't JSON",
        ),
        (
            "state.json",
            fine(state.replace("\"format\":1", "\"format\":2").as_bytes()),
            "it is for a newer `mosaic`",
        ),
        (
            "state.json",
            fine(
                state
                    .replace("\"format\":1", "\"format\":1,\"format\":2")
                    .as_bytes(),
            ),
            "has a field twice",
        ),
    ];
    for (path, answer, expected) in cases {
        let (address, answers, _) = serve_files(&made);
        answers.lock().unwrap().insert(path.to_owned(), answer);
        let files = get(&folder.with_list(&address), &url, V2).unwrap();
        assert!(files.folder.join("src/charts.mos").is_file());
        fs::rename(folder.at("charts"), folder.at("gone")).unwrap();
        let why = get(&folder.with_list(&address), &url, V2).unwrap_err();
        fs::rename(folder.at("gone"), folder.at("charts")).unwrap();
        assert!(why.to_string().contains(expected), "{path}: {why}");
        // Nothing of it is left behind.
        if let Ok(work) = fs::read_dir(folder.at("cache/packages/work")) {
            assert_eq!(work.count(), 1, "{path}");
        }
    }
}

/// How a server can fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    /// It takes the question and says nothing.
    Silent,
    /// A byte now and then.
    Slow,
    /// Enough at each moment, but without an end in sight.
    Drips,
    /// The address of another server.
    Leads,
    /// It never stops.
    Endless,
    /// It announces more than there may be.
    Large,
    /// It announces less than there is.
    Short,
    /// It announces more than there is.
    Long,
    Status(u32),
}

const HEAD: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n";

impl Fault {
    /// Answers a question that was read, with a file. `other`: the address of another server.
    fn answer(self, stream: &mut TcpStream, body: &[u8], other: &str) -> io::Result<()> {
        let length = match self {
            Self::Silent => return stream.read(&mut [0]).map(|_| ()),
            Self::Slow => return trickle(stream, b" ", 50),
            Self::Drips => return trickle(stream, &[b' '; 10], 60),
            Self::Leads => {
                write!(stream, "HTTP/1.1 301 Moved\r\nLocation: {other}/there\r\n")?;
                return write!(stream, "Connection: close\r\nContent-Length: 0\r\n\r\n");
            }
            Self::Status(status) => {
                return write!(
                    stream,
                    "HTTP/1.1 {status} No\r\nConnection: close\r\n\r\nno"
                );
            }
            Self::Endless => {
                write!(stream, "{HEAD}\r\n")?;
                loop {
                    stream.write_all(&[b' '; 1 << 16])?;
                }
            }
            Self::Large => 1 << 40,
            Self::Short => body.len() / 2,
            Self::Long => body.len() + 7,
        };
        write!(stream, "{HEAD}Content-Length: {length}\r\n\r\n")?;
        stream.write_all(body)
    }
}

/// Sends 1,900 bytes in parts, with a pause of some milliseconds after each.
fn trickle(stream: &mut TcpStream, part: &[u8], pause: u64) -> io::Result<()> {
    write!(stream, "{HEAD}Content-Length: 1900\r\n\r\n")?;
    for _ in 0..1900 / part.len() {
        stream.write_all(part)?;
        thread::sleep(Duration::from_millis(pause));
    }
    Ok(())
}

/// Sends half of a file. The question stays unread, so the system ends the connection without waiting for anybody.
fn break_off(stream: &mut TcpStream, body: &[u8]) -> io::Result<()> {
    write!(stream, "{HEAD}Content-Length: {}\r\n\r\n", body.len())?;
    stream.write_all(&body[..body.len() / 2])?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

/// Whoever reads what is wrong also has to learn what to do.
#[test]
fn every_fault_says_what_to_do() {
    let folder = Folder::two();
    folder.publish();
    let made = folder.made();
    let url = folder.url("charts");
    fs::rename(folder.at("charts"), folder.at("gone")).unwrap();
    let all = [
        "state.json",
        "list.json",
        "charts/versions.json",
        "charts/2.0.0.tar.gz",
    ];
    let later = "Try it again in some minutes";
    // Only one file for those that take seconds.
    for (fault, paths, expected, advice) in [
        (Fault::Silent, &all[3..], "is too slow", later),
        (Fault::Slow, &all[..1], "is too slow", later),
        (
            Fault::Leads,
            &all[..],
            "/there`, which isn't followed",
            "for its new address",
        ),
        (Fault::Endless, &all[..], "sends more than", later),
        (Fault::Large, &all[..], "sends more than", later),
        (Fault::Short, &all[..1], "it isn't JSON", later),
        (Fault::Short, &all[1..], "or only a part of it", later),
        (Fault::Long, &all[..3], "can't be read: ", later),
        // The list says how large an archive is, so even one byte more is too much.
        (Fault::Long, &all[3..], "sends more than", later),
        (
            Fault::Status(500),
            &all[..],
            "has the answer 500 and no file",
            later,
        ),
        (
            Fault::Status(403),
            &all[..],
            "has the answer 403 and no file",
            later,
        ),
        (
            Fault::Status(404),
            &all[..1],
            "it has no `state.json`",
            "Look at the address in",
        ),
        (Fault::Status(404), &all[1..], "it isn't there", later),
    ] {
        for wrong in paths {
            let (other, _, asked) = serve(Answers::new());
            let (answers, bad) = (made.clone(), (*wrong).to_owned());
            let address = listen(move |stream| {
                let path = read_question(stream)?;
                match answers.get(&path) {
                    Some(body) if path == bad => fault.answer(stream, body, &other),
                    Some(body) => stream.write_all(&fine(body)),
                    None => Ok(()),
                }
            });
            let why = get(&folder.with_list(&address), &url, V2).unwrap_err();
            let why = why.to_string();
            assert!(why.contains(expected), "{fault:?}, {wrong}: {why}");
            assert!(why.contains(advice), "{fault:?}, {wrong}: {why}");
            assert!(asked.lock().unwrap().is_empty(), "{fault:?}, {wrong}");
            let list = folder.with_list(&address).list(&address);
            assert_eq!(list.is_err(), !wrong.contains('/'), "{fault:?}, {wrong}");
        }
    }

    // The connection breaks in the middle.
    let state = made["state.json"].clone();
    let address = listen(move |stream| break_off(stream, &state));
    let why = folder.with_list(&address).list(&address).unwrap_err();
    let why = why.to_string();
    assert!(
        why.contains("can't be read: ") && why.contains(later),
        "{why}"
    );

    // A file may take only as long as its size needs.
    let address = listen(|stream| {
        read_question(stream)?;
        Fault::Drips.answer(stream, b"", "")
    });
    let host = Host::server(&address).unwrap();
    let why = host.get("state.json", 2000).unwrap_err().to_string();
    assert!(why.contains("is too slow") && why.contains(later), "{why}");

    // Nobody is there.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let why = folder.with_list(&address).list(&address).unwrap_err();
    let why = why.to_string();
    assert!(why.contains("can't be reached: "), "{why}");
    assert!(
        why.contains("Look at the address in `MOSAIC_PACKAGES`"),
        "{why}"
    );
}

/// A list with 1,000 packages, each with ten versions. How long it takes stands in the output of the tests.
#[test]
fn a_thousand_packages() {
    let folder = Folder::two();
    folder.publish();
    folder.app("");
    let mut files = folder.made();
    let mut packages = read_list(&files["list.json"]).unwrap();
    let mut state = State::read(&files["state.json"]).unwrap();
    let mut charts = Releases::read(&files["charts/versions.json"], "charts").unwrap();
    let hash = |text: String| hash_of(text.as_bytes());
    // Eight versions between the two that are there. Nobody asks for them.
    let some = |name: &str, version: Version, like: &Release| Release {
        version,
        hash: hash(format!("{name} {version}")),
        archive: hash(format!("{name} {version} packed")),
        commit: hash(name.to_owned())[7..47].to_owned(),
        tag: format!("v{version}"),
        size: 100_000,
        ..like.clone()
    };
    let like = charts.versions[0].clone();
    let between = (1..=8)
        .rev()
        .map(|minor| some("charts", Version::new(1, minor, 0), &like));
    drop(charts.versions.splice(1..1, between));
    let mut all = vec![charts];
    for number in 0..998 {
        let name = format!("package_{number:03}");
        let git = format!("https://github.com/somebody-{number}/{name}");
        let versions = (0..10).rev();
        let versions = versions.map(|minor| some(&name, Version::new(1, minor, 0), &like));
        let versions = versions.collect();
        packages.push(Listed {
            name: name.clone(),
            about: format!(
                "What a package says about itself in a sentence of the usual length, {number}"
            ),
            git: git.clone(),
            words: ["some", "more", "words"].map(str::to_owned).to_vec(),
            license: Some("MIT".to_owned()),
            version: Some(Version::new(1, 9, 0)),
            withdrawn: Vec::new(),
        });
        all.push(Releases {
            name,
            git,
            since: 0,
            versions,
        });
    }
    for package in &packages {
        let Listed {
            name, about, git, ..
        } = package;
        let text = format!(
            "about = \"{about}\"\ngit = \"{git}\"\nwords = [\"some\", \"more\", \"words\"]\n"
        );
        folder.write(&format!("many/packages/{name}.toml"), &text);
    }
    for releases in all {
        let text = releases.write();
        state
            .packages
            .insert(releases.name.clone(), hash_of(text.as_bytes()));
        files.insert(
            format!("{}/versions.json", releases.name),
            text.into_bytes(),
        );
    }
    let text = write_list(&packages);
    state.list = hash_of(text.as_bytes());
    files.insert("list.json".to_owned(), text.into_bytes());
    files.insert("state.json".to_owned(), state.write().into_bytes());

    let (address, _, asked) = serve_files(&files);
    // Does something, and gives what it has asked for, with the bytes of all that.
    let measure = |what: &str, work: &dyn Fn()| -> (Vec<String>, usize) {
        let start = Instant::now();
        work();
        let time = start.elapsed().as_millis();
        let mut asked = mem::take(&mut *asked.lock().unwrap());
        asked.sort();
        let bytes: usize = asked.iter().map(|path| files[path].len()).sum();
        // Not with `eprintln`, which nobody sees when the test passes.
        let line = format!("1,000 packages, {what}: {time} ms, {bytes} bytes in {asked:?}\n");
        let _ = io::stderr().write_all(line.as_bytes());
        (asked, bytes)
    };
    let store = folder.with_list(&address);
    let search = || {
        let list = store.list(&address).unwrap();
        assert_eq!(list.packages.len(), 1000);
        let found: Vec<&str> = list
            .search(&["plot".to_owned()])
            .iter()
            .map(|one| &*one.name)
            .collect();
        assert_eq!(found, ["charts"]);
    };
    let (asked, bytes) = measure("the first search", &search);
    assert_eq!(asked, ["list.json", "state.json"]);
    assert!(bytes < 500_000, "{bytes}");
    assert_eq!(measure("the next search", &search).0, [""; 0]);

    let url = folder.url("charts");
    let resolver = Resolver {
        store: folder.with_list(&address),
        save_lock: true,
    };
    let place = Place::parse(&url).unwrap();
    let add = || {
        let added = resolver.add(&folder.at("app"), &place, None, &mut texts());
        assert_eq!(added.unwrap().packages.diagnostics, []);
    };
    let (asked, bytes) = measure("the first add, without a search", &add);
    let mut different = asked.clone();
    different.dedup();
    let expected = [
        "charts/2.0.0.tar.gz",
        "charts/versions.json",
        "colors/1.0.0.tar.gz",
        "colors/versions.json",
        "list.json",
        "state.json",
    ];
    assert_eq!(different, expected);
    let count = |path: &str| asked.iter().filter(|one| *one == path).count();
    assert_eq!((count("list.json"), count("state.json")), (1, 1));
    assert!(bytes < 500_000, "{bytes}");
    fs::remove_dir_all(folder.at("cache/packages")).unwrap();
    folder.app("");
    fs::remove_file(folder.at("app/mosaic.lock")).unwrap();
    let (_, bytes) = measure("an add after a search", &add);
    assert!(bytes < 50_000, "{bytes}");

    // The list as it is today, a repository. This one is on the same disk.
    folder.commit("many", &[]);
    let url = folder.url("many");
    let store = Store {
        files: None,
        ..folder.with_list(&address)
    };
    let list = || assert_eq!(store.list(&url).unwrap().packages.len(), 1000);
    measure("the first search in a repository", &list);
    measure("the next search in a repository", &list);
    folder.git("many", &["gc", "--quiet"], b"");
    let size = folder
        .git("many", &["count-objects", "-v"], b"")
        .replace('\n', ", ");
    let _ = io::stderr().write_all(format!("1,000 packages, the repository: {size}\n").as_bytes());
}

/// Files that fit together, but say something that can't be.
#[test]
fn a_list_that_makes_no_sense() {
    let folder = Folder::two();
    folder.publish();
    let list = fs::read_to_string(folder.at("files/list.json")).unwrap();
    let state = fs::read_to_string(folder.at("files/state.json")).unwrap();
    let first = list.lines().nth(1).unwrap();
    for (new, expected) in [
        (
            list.replacen(first, &format!("{first}\n{first}"), 1),
            "the package `charts` is there twice",
        ),
        (
            list.replace("\"colors\"", "\"alpha\""),
            "aren't in the order of their names",
        ),
        (
            list.replace("\"charts\"", "\"../charts\""),
            "`name` is missing, or isn't what it should be",
        ),
        (
            list.replace("file:///", "ext::sh "),
            "`git` is missing, or isn't what it should be",
        ),
        (list.replace("About", "\\u001b"), "`about` is a single line"),
    ] {
        fs::write(folder.at("files/list.json"), &new).unwrap();
        let old = hash_of(list.as_bytes());
        let state = state.replace(&old, &hash_of(new.as_bytes()));
        fs::write(folder.at("files/state.json"), state).unwrap();
        let why = folder.store().list(&folder.at("files").to_string_lossy());
        let why = why.unwrap_err().to_string();
        assert!(why.contains(expected), "{expected}: {why}");
    }
}

/// While the files change, a reader can have the state from before.
#[test]
fn a_new_state_after_the_last_question() {
    let folder = Folder::two();
    folder.publish();
    let (address, answers, _) = serve_files(&folder.made());
    let store = folder.with_list(&address);
    let url = folder.url("charts");
    assert_eq!(store.versions(&url), Ok(vec![V1, V2]));
    folder.tagged("charts", "2.1.0", &[]);
    folder.publish();
    let new = folder.made().into_iter();
    *answers.lock().unwrap() = new.map(|(path, bytes)| (path, fine(&bytes))).collect();
    assert_eq!(store.versions(&url), Ok(vec![V1, V2, v("2.1.0")]));
}

/// A server packs the files of a list for whoever asks for that. A `curl` that can't unpack gets them as they are.
#[test]
fn packed_files() {
    let text = "[1, 2, 3]\n".repeat(1000).into_bytes();
    let packed = gzip(&text);
    assert!(packed.len() < 200);
    let sent = Arc::new(Mutex::new(Vec::new()));
    let (body, notes) = (text.clone(), Arc::clone(&sent));
    let address = listen(move |stream| {
        let head = read_head(stream)?.to_lowercase();
        let asks = |line: &str| line.starts_with("accept-encoding:") && line.contains("gzip");
        // Some servers say of an archive that it is packed text, without a question.
        let is_archive = head.starts_with("get /a.tar.gz ");
        let is_packed = is_archive || head.lines().any(asks) && !head.starts_with("get /plain/");
        notes.lock().unwrap().push(is_packed);
        if !is_packed {
            return stream.write_all(&fine(&body));
        }
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            packed.len()
        );
        stream.write_all(&[head.as_bytes(), &packed].concat())
    });
    let host = Host::server(&address).unwrap();
    let most = text.len() as u64;
    assert_eq!(host.get("list.json", most), Ok(Some(text.clone())));
    // The one of Windows may be too old.
    assert!(cfg!(windows) || sent.lock().unwrap()[..] == [true]);
    assert_eq!(host.get("plain/list.json", most), Ok(Some(text.clone())));
    assert_eq!(host.get("a.tar.gz", most), Ok(Some(gzip(&text))));
    // A small answer can be a large file.
    let why = host.get("list.json", most - 1).unwrap_err().to_string();
    assert!(why.contains("sends more than 9999 bytes"), "{why}");

    if cfg!(windows) {
        return;
    }
    let old = r#"for argument; do
  if [ "$argument" = --compressed ]; then
    echo "curl: option --compressed: the installed libcurl version doesn't support this" >&2
    exit 2
  fi
done
exec curl "$@""#;
    let curl = || {
        let mut command = Command::new("sh");
        command.args(["-c", old, "sh"]);
        command
    };
    sent.lock().unwrap().clear();
    let got = fetch(&curl, &format!("{address}/list.json"), most);
    assert_eq!(got, Ok(Some(text)));
    assert_eq!(sent.lock().unwrap()[..], [false]);
}

#[test]
fn which_servers_can_be_asked() {
    for (address, is_good) in [
        ("https://packages.example", true),
        ("https://mirror.example/mosaic/", true),
        ("http://127.0.0.1:8080", true),
        ("http://localhost/mosaic", true),
        ("http://[::1]:80", true),
        ("http://packages.example", false),
        ("http://127.0.0.1.example", false),
        ("http://ana@127.0.0.1", false),
        ("http://127.0.0.1@packages.example", false),
        ("ftp://packages.example", false),
        ("file:///srv/list", false),
        ("https://ana:secret@packages.example", false),
        ("https://packages.example/?a", false),
        ("https://packages.example/a b", false),
        ("https://", false),
        ("-o/x", false),
        ("list", false),
    ] {
        assert_eq!(Host::server(address).is_some(), is_good, "{address}");
    }
    // Something that isn't there is no mistake.
    let (address, ..) = serve(Answers::new());
    let host = Host::server(&address).unwrap();
    assert_eq!(host.get("state.json", MOST_JSON), Ok(None));
    assert_eq!(host.get("../x", 0), Ok(None));
}

#[test]
fn days() {
    for (days, expected) in [
        (0, "1970-01-01"),
        (59, "1970-03-01"),
        (11_016, "2000-02-29"),
        (20_588, "2026-05-15"),
        (47_540, "2100-02-28"),
        (47_541, "2100-03-01"),
    ] {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(days * 86_400 + 86_399);
        assert_eq!(day_of(time), expected);
    }
}
