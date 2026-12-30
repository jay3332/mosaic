//! The Secret Service of the desktop over D-Bus: GNOME Keyring, KWallet, KeePassXC and others.
//! <https://specifications.freedesktop.org/secret-service/latest-single/>

use std::sync::OnceLock;
use std::time::Instant;

use crate::{Ask, Owner, Told};

/// The client of the windows. It wants the two functions below from the module above it.
#[path = "../../../mosaic_shell/src/unix/bus.rs"]
#[allow(
    dead_code,
    unexpected_cfgs,
    reason = "windows need more of it, and have features"
)]
mod bus;

use bus::{Bus, DAEMON, Kind, Message, Writer};

/// ms since the first call.
fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

mod uri {
    /// `%20` is a space.
    pub(super) fn decode(text: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len());
        let mut rest = text;
        while let Some((byte, after)) = rest.split_first() {
            let digits = after.get(..2).and_then(|two| std::str::from_utf8(two).ok());
            let number = digits.and_then(|two| u8::from_str_radix(two, 16).ok());
            match number.filter(|_| *byte == b'%') {
                Some(number) => {
                    out.push(number);
                    rest = &after[2..];
                }
                None => {
                    out.push(*byte);
                    rest = after;
                }
            }
        }
        out
    }
}

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const OF_SERVICE: &str = "org.freedesktop.Secret.Service";
const OF_COLLECTION: &str = "org.freedesktop.Secret.Collection";
const OF_ITEM: &str = "org.freedesktop.Secret.Item";
const OF_PROMPT: &str = "org.freedesktop.Secret.Prompt";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The path of something that isn't there.
const NOWHERE: &str = "/";

/// ms for an answer without a person. The bus may have to start the service first.
const PATIENCE: f64 = 30_000.0;

pub(crate) struct Place {
    owner: Owner,
}

impl Place {
    pub fn new(owner: Owner) -> Self {
        Self { owner }
    }

    /// With a connection for each call: the service may have been started since the last one, and a session of it ends with the connection.
    pub fn ask(&mut self, name: &str, ask: Ask) -> Told {
        let Some(bus) = Bus::session() else {
            return Told::Unsupported;
        };
        let mut call = Call {
            bus,
            owner: &self.owner,
            name,
            has_display: ["WAYLAND_DISPLAY", "DISPLAY"]
                .iter()
                .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty())),
        };
        let done = match ask {
            Ask::Get => call.get(),
            Ask::Set(text) => call.set(&text),
            Ask::Remove => call.remove(),
        };
        match done {
            Ok(told) | Err(told) => told,
        }
    }
}

/// What it has got, or what the program is told in its place.
type Outcome<T> = Result<T, Told>;

struct Call<'a> {
    bus: Bus,
    owner: &'a Owner,
    name: &'a str,
    /// Whether the service can ask the person. Without a display, its question would be nowhere, or in front of somebody else.
    has_display: bool,
}

fn strange() -> Told {
    Told::Failed("the keyring gave an answer that isn't known".to_owned())
}

/// What an error of the bus or of the service is for a program. `text` says more for people.
fn problem(error: &str, text: &str) -> Told {
    const NOBODY: [&str; 4] = [
        "org.freedesktop.DBus.Error.ServiceUnknown",
        "org.freedesktop.DBus.Error.NameHasNoOwner",
        "org.freedesktop.DBus.Error.UnknownObject",
        "org.freedesktop.DBus.Error.NotSupported",
    ];
    match error {
        "org.freedesktop.Secret.Error.IsLocked" => Told::Locked,
        "org.freedesktop.DBus.Error.AccessDenied" => Told::Refused,
        // It is known, and can't be started.
        _ if NOBODY.contains(&error) || error.starts_with("org.freedesktop.DBus.Error.Spawn.") => {
            Told::Unsupported
        }
        _ if text.is_empty() => Told::Failed(format!("the keyring says {error}")),
        _ => Told::Failed(format!("the keyring says: {text}")),
    }
}

impl Call<'_> {
    fn call(
        &mut self,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: impl FnOnce(&mut Writer),
    ) -> Outcome<Message> {
        let call = (self.bus).call(SERVICE, path, interface, member, signature, body);
        let answer = self.bus.answer_or_error(call, PATIENCE);
        let answer = answer.ok_or_else(|| Told::Failed("the keyring doesn't answer".to_owned()))?;
        if answer.kind == Some(Kind::Return) {
            return Ok(answer);
        }
        let says_why = answer.signature.starts_with('s');
        let text = says_why.then(|| answer.body().string()).flatten();
        Err(problem(&answer.error, text.unwrap_or_default()))
    }

    fn write_attributes(&self, w: &mut Writer) {
        let all = [
            ("app", self.owner.id.as_str()),
            ("name", self.name),
            ("xdg:schema", "dev.mosaic.Secret"),
        ];
        w.array(8, |w| {
            for (key, value) in all {
                w.align(8);
                w.string(key);
                w.string(value);
            }
        });
    }

    /// The items with this name, first those that are open and then those that are locked.
    fn items(&mut self) -> Outcome<[Vec<String>; 2]> {
        let mut attributes = Writer::default();
        self.write_attributes(&mut attributes);
        let found = self.call(SERVICE_PATH, OF_SERVICE, "SearchItems", "a{ss}", |w| {
            *w = attributes;
        })?;
        let mut body = found.body();
        let mut paths = || {
            let mut list = body.array(4)?;
            let mut paths = Vec::new();
            while !list.is_empty() {
                paths.push(list.string()?.to_owned());
            }
            Some(paths)
        };
        match (found.signature.as_str(), paths(), paths()) {
            ("aoao", Some(open), Some(locked)) => Ok([open, locked]),
            _ => Err(strange()),
        }
    }

    /// The collection for what programs keep, or none if there isn't one yet.
    fn collection(&mut self) -> Outcome<Option<String>> {
        let write = |w: &mut Writer| w.string("default");
        let found = self.call(SERVICE_PATH, OF_SERVICE, "ReadAlias", "s", write)?;
        let path = path_in(&found)?;
        Ok((path != NOWHERE).then_some(path))
    }

    fn is_locked(&mut self, collection: &str) -> Outcome<bool> {
        let found = self.call(collection, PROPERTIES, "Get", "ss", |w| {
            w.string(OF_COLLECTION);
            w.string("Locked");
        })?;
        let mut body = found.body();
        match body.signature() {
            Some("b") => body.bool().ok_or_else(strange),
            _ => Err(strange()),
        }
    }

    fn unlock(&mut self, path: &str) -> Outcome<()> {
        let found = self.call(SERVICE_PATH, OF_SERVICE, "Unlock", "ao", |w| {
            w.array(4, |w| w.string(path));
        })?;
        let mut body = found.body();
        let prompt = body.array(4).and_then(|_| body.string());
        let prompt = prompt.ok_or_else(strange)?.to_owned();
        self.prompt(&prompt)
    }

    /// Lets the service ask the person, if there is something to ask, and waits for that however long it takes.
    fn prompt(&mut self, prompt: &str) -> Outcome<()> {
        if prompt == NOWHERE {
            return Ok(());
        }
        if !self.has_display {
            return Err(Told::Locked);
        }
        (self.bus).listen(&format!(
            "type='signal',interface='{OF_PROMPT}',path='{prompt}'"
        ));
        (self.bus).listen(&format!(
            "type='signal',interface='{DAEMON}',member='NameOwnerChanged',arg0='{SERVICE}'"
        ));
        // No window of the program that it would belong to.
        self.call(prompt, OF_PROMPT, "Prompt", "s", |w| w.string(""))?;
        loop {
            while let Some(message) = self.bus.next() {
                if message.path == prompt && message.is_signal(OF_PROMPT, "Completed") {
                    return match message.body().bool() {
                        Some(false) => Ok(()),
                        Some(true) => Err(Told::Refused),
                        None => Err(strange()),
                    };
                }
                if message.is_signal(DAEMON, "NameOwnerChanged")
                    && message.body().string() == Some(SERVICE)
                {
                    return Err(Told::Failed("the keyring has ended".to_owned()));
                }
            }
            self.bus.wait(now() + 60_000.0);
            if !self.bus.exchange() {
                return Err(Told::Failed("the session has ended".to_owned()));
            }
        }
    }

    /// Items that can be read or removed. Some services find none in a collection that is locked.
    fn open_items(&mut self) -> Outcome<Vec<String>> {
        let [open, locked] = self.items()?;
        if !open.is_empty() {
            return Ok(open);
        }
        if let Some(item) = locked.first() {
            self.unlock(item)?;
            return Ok(locked);
        }
        let Some(collection) = self.collection()? else {
            return Ok(Vec::new());
        };
        if !self.is_locked(&collection)? {
            return Ok(Vec::new());
        }
        self.unlock(&collection)?;
        let [open, _] = self.items()?;
        Ok(open)
    }

    /// The texts go over the bus of this person as they are. Who can listen there can ask the service too.
    fn session(&mut self) -> Outcome<String> {
        let found = self.call(SERVICE_PATH, OF_SERVICE, "OpenSession", "sv", |w| {
            w.string("plain");
            w.signature("s");
            w.string("");
        })?;
        let mut body = found.body();
        let session = body.skip("v").and_then(|()| body.string());
        Ok(session.ok_or_else(strange)?.to_owned())
    }

    fn get(&mut self) -> Outcome<Told> {
        let items = self.open_items()?;
        let Some(item) = items.first() else {
            return Ok(Told::Nothing);
        };
        let session = self.session()?;
        let found = self.call(item, OF_ITEM, "GetSecret", "o", |w| w.string(&session))?;
        if found.signature != "(oayays)" {
            return Err(strange());
        }
        let mut body = found.body();
        let mut read = || {
            body.skip("oay")?;
            let mut list = body.array(1)?;
            let mut bytes = Vec::new();
            while !list.is_empty() {
                bytes.push(list.byte()?);
            }
            Some(bytes)
        };
        match read().map(String::from_utf8) {
            Some(Ok(text)) => Ok(Told::Text(text)),
            Some(Err(_)) => Ok(Told::Failed("the secret is no text".to_owned())),
            None => Err(strange()),
        }
    }

    fn set(&mut self, text: &str) -> Outcome<Told> {
        let collection = match self.collection()? {
            Some(collection) => {
                if self.is_locked(&collection)? {
                    self.unlock(&collection)?;
                }
                collection
            }
            None => self.new_collection()?,
        };
        let session = self.session()?;
        let label = format!("{}: {}", self.owner.name, self.name);
        let mut body = Writer::default();
        body.array(8, |w| {
            w.entry("org.freedesktop.Secret.Item.Label", "s");
            w.string(&label);
            w.entry("org.freedesktop.Secret.Item.Attributes", "a{ss}");
            self.write_attributes(w);
        });
        body.align(8);
        body.string(&session);
        body.array(1, |_| {});
        body.array(1, |w| text.bytes().for_each(|byte| w.byte(byte)));
        body.string("text/plain; charset=utf8");
        body.bool(true); // in place of the one before
        let made = self.call(
            &collection,
            OF_COLLECTION,
            "CreateItem",
            "a{sv}(oayays)b",
            |w| *w = body,
        )?;
        self.finish_with_prompt(&made)?;
        Ok(Told::Done)
    }

    /// The first program that keeps something makes the collection, and the service asks for its password.
    fn new_collection(&mut self) -> Outcome<String> {
        if !self.has_display {
            return Err(Told::Locked);
        }
        let made = self.call(
            SERVICE_PATH,
            OF_SERVICE,
            "CreateCollection",
            "a{sv}s",
            |w| {
                w.array(8, |w| {
                    w.entry("org.freedesktop.Secret.Collection.Label", "s");
                    w.string("Default");
                });
                w.string("default");
            },
        )?;
        self.finish_with_prompt(&made)?;
        self.collection()?.ok_or_else(strange)
    }

    /// For an answer with a path that may be nowhere yet, and a prompt.
    fn finish_with_prompt(&mut self, answer: &Message) -> Outcome<()> {
        let mut body = answer.body();
        let prompt = body.string().and_then(|_| body.string());
        self.prompt(prompt.ok_or_else(strange)?)
    }

    fn remove(&mut self) -> Outcome<Told> {
        for item in self.open_items()? {
            let prompt = self.call(&item, OF_ITEM, "Delete", "", |_| {})?;
            let prompt = path_in(&prompt)?;
            self.prompt(&prompt)?;
        }
        Ok(Told::Done)
    }
}

fn path_in(answer: &Message) -> Outcome<String> {
    let path = answer.body().string().map(str::to_owned);
    path.ok_or_else(strange)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_told_apart() {
        for (error, expected) in [
            ("org.freedesktop.DBus.Error.ServiceUnknown", "Unsupported"),
            (
                "org.freedesktop.DBus.Error.Spawn.ChildExited",
                "Unsupported",
            ),
            ("org.freedesktop.Secret.Error.IsLocked", "Locked"),
            ("org.freedesktop.DBus.Error.AccessDenied", "Refused"),
            ("a.b", "Failed(\"the keyring says: why\")"),
        ] {
            assert_eq!(format!("{:?}", problem(error, "why")), expected);
        }
        assert_eq!(uri::decode(b"/a%20b%2"), b"/a b%2");
    }
}
