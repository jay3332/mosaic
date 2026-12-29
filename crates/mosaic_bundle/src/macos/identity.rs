//! Signing with an identity from the keychain, and notarizing. Only Apple's own tools can do either.

use crate::tool::{Folder, run};
use crate::tree::{Node, Tree};
use crate::xml::{Dict, Plist};
use crate::{App, Error, Options, Permission};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// With what an app is signed for other people's computers.
pub(super) struct Identity<'a> {
    /// The name of a certificate in the keychain, or its hash.
    name: &'a str,
    /// What `notarytool` calls the account that it keeps in the keychain.
    profile: Option<&'a str>,
}

impl<'a> Identity<'a> {
    pub fn new(options: &'a Options) -> Result<Option<Identity<'a>>, Error> {
        let profile = options.notary_profile.as_deref();
        match (options.mac_identity.as_deref(), profile) {
            (Some(name), profile) => Ok(Some(Identity { name, profile })),
            (None, None) => Ok(None),
            (None, Some(_)) => Err(Error::Key(
                "for macOS is missing, and Apple only notarizes what is signed. Name it in MOSAIC_MACOS_IDENTITY".into(),
            )),
        }
    }

    fn sign(&self, path: &Path, more: &[&str]) -> Result<(), Error> {
        let mut command = Command::new("codesign");
        command.args(["--force", "--sign", self.name]);
        // Without an identity there is nothing whose time would matter.
        if self.name == "-" {
            command.arg("--timestamp=none");
        } else {
            mosaic_base::progress::say("Gets the time for the signature from timestamp.apple.com");
            command.arg("--timestamp");
        }
        let install =
            "Only macOS has it. Make this package on a Mac, or without MOSAIC_MACOS_IDENTITY";
        run(command.args(more).arg(path), "`codesign`", install)?;
        Ok(())
    }

    /// Signs the files of an `.app`, whose names begin with `Contents/`. When it isn't put into anything else, it is notarized too.
    pub fn app(&self, app: &App, tree: &mut Tree, is_last: bool) -> Result<(), Error> {
        let folder = Folder::new()?;
        let path = folder.path().join(app.file_name() + ".app");
        tree.write(&path)?;
        // The hardened runtime, without which nothing is notarized.
        let mut more = vec!["--options", "runtime"];
        let rights = rights(app);
        let file = folder.path().join("rights.plist");
        let name = file.to_string_lossy();
        if !rights.is_empty() {
            let data = Plist::from(rights).file();
            std::fs::write(&file, data).map_err(|e| Error::file(&file, e))?;
            more.extend(["--entitlements", &name]);
        }
        self.sign(&path, &more)?;
        if is_last && self.profile.is_some() {
            let zip = folder.path().join("app.zip");
            let mut ditto = Command::new("ditto");
            ditto
                .args(["-c", "-k", "--keepParent"])
                .arg(&path)
                .arg(&zip);
            run(&mut ditto, "`ditto`", "It is a part of macOS")?;
            self.notarize(&zip, &path)?;
        }
        for (name, node) in &mut tree.0 {
            if let Node::File { data, .. } = node {
                let path = path.join(name);
                *data = std::fs::read(&path).map_err(|e| Error::file(&path, e))?;
            }
        }
        // Where `stapler` puts what Apple has answered.
        let ticket = "Contents/CodeResources";
        if let Ok(data) = std::fs::read(path.join(ticket)) {
            tree.file(ticket, data);
        }
        Ok(())
    }

    /// Signs and notarizes a disk image.
    pub fn image(&self, name: &str, data: &[u8]) -> Result<Vec<u8>, Error> {
        let folder = Folder::new()?;
        let path = folder.path().join(name);
        std::fs::write(&path, data).map_err(|e| Error::file(&path, e))?;
        self.sign(&path, &[])?;
        self.notarize(&path, &path)?;
        std::fs::read(&path).map_err(|e| Error::file(&path, e))
    }

    /// Lets Apple look at a file, and attaches the answer to that file or to what is in it.
    fn notarize(&self, file: &Path, to: &Path) -> Result<(), Error> {
        let Some(profile) = self.profile else {
            return Ok(());
        };
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        mosaic_base::progress::say(&format!(
            "Sends {name} to Apple to be notarized and waits, mostly for some minutes"
        ));
        let xcrun = |arguments: &[&str], file: Option<&Path>| {
            let mut command = Command::new("xcrun");
            command.args(arguments).args(file);
            let tool = format!("`{}`", arguments[0]);
            run(
                &mut command,
                &tool,
                "This installs it: xcode-select --install",
            )
        };
        let account = ["--keychain-profile", profile];
        let submit = ["notarytool", "submit", "--wait", "--output-format", "json"];
        let answer = match xcrun(&[&submit[..], &account].concat(), Some(file)) {
            // Apple's documents don't say whether it is a failure of `notarytool` when Apple says no.
            Err(Error::Tool { message, .. }) if !values(&message, "id").is_empty() => message,
            other => other?,
        };
        let status = values(&answer, "status").pop().unwrap_or_default();
        if status != "Accepted" {
            let id = values(&answer, "id").pop().unwrap_or_default();
            let log = xcrun(&[&["notarytool", "log", &id][..], &account].concat(), None);
            let mut lines = vec![format!("Apple's answer for {name} is `{status}`")];
            lines.extend(log.iter().flat_map(|log| values(log, "message")));
            lines.truncate(8);
            return Err(Error::Tool {
                tool: "Notarizing".into(),
                message: lines.join("\n"),
            });
        }
        // Sometimes Apple accepts something a moment before the ticket can be had.
        let mut result = Ok(String::new());
        for wait in [0, 5, 15] {
            std::thread::sleep(Duration::from_secs(wait));
            result = xcrun(&["stapler", "staple"], Some(to));
            if result.is_ok() {
                break;
            }
        }
        result.map(|_| ())
    }
}

/// What a program with the hardened runtime may still ask the user for.
fn rights(app: &App) -> Dict {
    let mut rights = Dict::new();
    for (permission, _) in &app.permissions {
        let name = match permission {
            Permission::Camera => "device.camera",
            Permission::Microphone => "device.audio-input",
            Permission::Location => "personal-information.location",
            Permission::Photos => "personal-information.photos-library",
            Permission::Contacts => "personal-information.addressbook",
            Permission::Calendars => "personal-information.calendars",
            Permission::Internet | Permission::Bluetooth | Permission::Notifications => continue,
        };
        rights.set(&format!("com.apple.security.{name}"), true);
    }
    rights
}

/// All texts with this name in JSON.
fn values(json: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for rest in json.split(&format!("\"{name}\"")).skip(1) {
        let text = rest.trim_start().strip_prefix(':').map(str::trim_start);
        let Some(text) = text.and_then(|t| t.strip_prefix('"')) else {
            continue;
        };
        let mut value = String::new();
        let mut signs = text.chars();
        while let Some(c) = signs.next().filter(|c| *c != '"') {
            value.push(if c == '\\' {
                signs.next().unwrap_or(c)
            } else {
                c
            });
        }
        out.push(value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read() {
        let answer = r#"{"id":"2efe2717","message":"Processing complete", "status" : "Invalid"}"#;
        assert_eq!(values(answer, "status"), ["Invalid"]);
        assert_eq!(values(answer, "id"), ["2efe2717"]);
        let log = r#"{"issues": [{"message": "Not \"signed\"."}, {"message": null}, {"message": "a\/b"}]}"#;
        assert_eq!(values(log, "message"), ["Not \"signed\".", "a/b"]);
    }
}
