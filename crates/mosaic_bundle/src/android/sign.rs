//! Signatures of packages for Android: that of JAR files, which Android 6 and Google Play read, and version 2 of Android's own.

use super::der;
use super::rsa::{Key, pem};
use crate::Error;
use crate::hash::{base64, from_base64, sha256};
use crate::out::{clean, part};
use crate::zip::{Pack, Zip};
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// With what packages for Android are signed.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Signing {
    /// With a key that only exists for tests. It is made and written into this file when that doesn't exist. Nothing that is signed with it
    /// should be given to others: an app can only be updated by one with the same key.
    Test(PathBuf),
    /// With the RSA key and the certificates in this file, in the form of PEM: `-----BEGIN PRIVATE KEY-----` and `-----BEGIN CERTIFICATE-----`.
    Pem(PathBuf),
    /// With a key from a store of Java's `keytool`, by the tools of Android and Java. They read the password from the variable of the
    /// environment `MOSAIC_ANDROID_KEYSTORE_PASSWORD`, and that of the key, if it has another one, from `MOSAIC_ANDROID_KEY_PASSWORD`.
    Keystore {
        /// The store.
        path: PathBuf,
        /// The name of the key in it.
        alias: String,
    },
}

pub(super) const STORE_PASSWORD: &str = "MOSAIC_ANDROID_KEYSTORE_PASSWORD";
pub(super) const KEY_PASSWORD: &str = "MOSAIC_ANDROID_KEY_PASSWORD";

impl Signing {
    /// What the environment says: `MOSAIC_ANDROID_KEY` is a file for [`Signing::Pem`], `MOSAIC_ANDROID_KEYSTORE` with
    /// `MOSAIC_ANDROID_KEY_ALIAS` a store for [`Signing::Keystore`]. Without them, a test key in this folder. When its name
    /// is empty, signing is an error.
    pub fn from_env(folder: &Path) -> Signing {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
        if let Some(path) = var("MOSAIC_ANDROID_KEY") {
            return Signing::Pem(path.into());
        }
        if let Some(path) = var("MOSAIC_ANDROID_KEYSTORE") {
            let alias = var("MOSAIC_ANDROID_KEY_ALIAS").unwrap_or_default();
            return Signing::Keystore {
                path: path.into(),
                alias: alias.to_string_lossy().into_owned(),
            };
        }
        Signing::Test(match folder.as_os_str().is_empty() {
            true => PathBuf::new(),
            false => folder.join("android-test-key.pem"),
        })
    }
}

/// A key with its certificates, that of the key itself first.
pub(super) struct Signer {
    key: Key,
    certificates: Vec<Vec<u8>>,
}

impl fmt::Debug for Signer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Signer")
    }
}

impl Signer {
    pub fn read(path: &Path) -> Result<Signer, Error> {
        let data = std::fs::read(path).map_err(|e| Error::file(path, e))?;
        let text = match str::from_utf8(&data) {
            Ok(text) => Signer::parse(text),
            Err(_) if matches!(data[..], [0xff, 0xfe, ..] | [0xfe, 0xff, ..]) => {
                Err("is in UTF-16, which PowerShell writes. Save the file as UTF-8")
            }
            Err(_) => Err(
                "isn't in the form of PEM. For a store (.jks, .p12), set MOSAIC_ANDROID_KEYSTORE instead, MOSAIC_ANDROID_KEY_ALIAS and \
                 MOSAIC_ANDROID_KEYSTORE_PASSWORD",
            ),
        };
        text.map_err(|why| Error::Key(format!("in {} {why}", path.display())))
    }

    /// The error never says anything from the text.
    fn parse(text: &str) -> Result<Signer, &'static str> {
        let (mut key, mut certificates) = (None, Vec::new());
        let mut rest = text;
        while let Some((_, after)) = rest.split_once("-----BEGIN ") {
            let damaged = || "is damaged";
            let (kind, after) = after.split_once("-----").ok_or_else(damaged)?;
            let (body, after) = after.split_once("-----END ").ok_or_else(damaged)?;
            rest = after;
            match kind {
                "PRIVATE KEY" | "RSA PRIVATE KEY" if !body.contains(':') => {
                    let data = from_base64(body).ok_or_else(damaged)?;
                    let read = Key::read(&data);
                    key = Some(
                        read.ok_or("isn't one for RSA with at least 1024 bits, or is damaged")?,
                    );
                }
                "CERTIFICATE" => certificates.push(from_base64(body).ok_or_else(damaged)?),
                "ENCRYPTED PRIVATE KEY" | "PRIVATE KEY" | "RSA PRIVATE KEY" => {
                    return Err(
                        "needs a password in this form. Use a store of `keytool` for it, with MOSAIC_ANDROID_KEYSTORE",
                    );
                }
                "EC PRIVATE KEY" | "DSA PRIVATE KEY" => {
                    return Err(
                        "isn't one for RSA. Another kind needs a store, with MOSAIC_ANDROID_KEYSTORE",
                    );
                }
                _ => {}
            }
        }
        let key = key.ok_or("isn't there: the file has no `BEGIN PRIVATE KEY`")?;
        let first = certificates
            .first()
            .ok_or("has no certificate, which has to be in the same file")?;
        let public = Certificate::read(first).ok_or("has a damaged certificate")?;
        if public.key != key.public() {
            return Err("doesn't belong to the first certificate in the file");
        }
        Ok(Signer { key, certificates })
    }

    /// The test key in this file, or a new one.
    pub fn test(path: &Path) -> Result<Signer, Error> {
        if path.as_os_str().is_empty() {
            return Err(crate::no_folder("the test key for Android"));
        }
        mosaic_base::progress::say(
            "Signs with a test key, so don't give this package to others. MOSAIC_ANDROID_KEY or MOSAIC_ANDROID_KEYSTORE names your own key",
        );
        match Signer::read(path) {
            Err(Error::File(_, e)) if e.kind() == ErrorKind::NotFound => {}
            Err(Error::Key(why)) => {
                return Err(Error::Key(format!(
                    "{why}. It is only for tests, so you can delete it. Devices then want apps that were signed with it to be removed first"
                )));
            }
            read => return read,
        }
        let (key, data) = Key::generate()?;
        let text = pem("PRIVATE KEY", &data) + &pem("CERTIFICATE", &certificate(&key)?);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| Error::file(folder, e))?;
        }
        // Another build can do this right now. The first one's key stays, and it gets its name when it is complete.
        let folder = path.parent().unwrap_or(Path::new(""));
        clean(folder);
        let part = part(folder)?;
        let written = write_secret(&part, text.as_bytes()).and_then(|()| {
            let linked = std::fs::hard_link(&part, path);
            match linked {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => {
                    // Not every disk has a second name for a file.
                    write_secret(path, text.as_bytes())
                }
                other => other,
            }
        });
        let _ = std::fs::remove_file(&part);
        match written {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(Error::file(path, e)),
            _ => Signer::read(path),
        }
    }
}

/// Only the user can read the file.
fn write_secret(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(data)
}

/// A certificate for a test key, signed by itself.
fn certificate(key: &Key) -> Result<Vec<u8>, Error> {
    let public = key.public();
    let mut number = sha256(&public)[..8].to_vec();
    number[0] = number[0] & 0x7f | 1;
    let algorithm = der::sequence(&[der::RSA_SHA256.to_vec(), der::NULL.to_vec()]);
    // The name that the test keys of Android's own tools have, by which people and stores know them.
    let part = |kind: &[u8], tag, text: &str| {
        let part = der::sequence(&[kind.to_vec(), der::tagged(tag, text.as_bytes())]);
        der::tagged(0x31, &part)
    };
    let name = der::sequence(&[
        part(der::COUNTRY, 19, "US"),
        part(der::ORGANIZATION, 12, "Android"),
        part(der::COMMON_NAME, 12, "Android Debug"),
    ]);
    let content = der::sequence(&[
        // Version 3.
        der::tagged(0xa0, &der::integer(&[2])),
        der::integer(&number),
        algorithm.clone(),
        name.clone(),
        der::sequence(&[
            der::tagged(23, b"200101000000Z"),
            der::tagged(24, b"20991231235959Z"),
        ]),
        name,
        public,
    ]);
    let mut signature = vec![0];
    signature.extend(key.sign(&content)?);
    Ok(der::sequence(&[
        content,
        algorithm,
        der::tagged(3, &signature),
    ]))
}

/// The parts of a certificate that signatures repeat.
struct Certificate<'a> {
    number: &'a [u8],
    issuer: &'a [u8],
    key: &'a [u8],
}

impl Certificate<'_> {
    fn read(data: &[u8]) -> Option<Certificate<'_>> {
        let mut all = der::Reader(data).inside(0x30)?.inside(0x30)?;
        if all.0.first() == Some(&0xa0) {
            all.whole()?;
        }
        let number = all.whole()?;
        all.whole()?;
        let issuer = all.whole()?;
        // How long it is valid, and whose it is.
        all.whole()?;
        all.whole()?;
        Some(Certificate {
            number,
            issuer,
            key: all.whole()?,
        })
    }
}

/// `name: value` in lines of at most 72 bytes.
fn line(out: &mut String, name: &str, value: &str) {
    let text = format!("{name}: {value}");
    let mut room = 70;
    let mut used = 0;
    for c in text.chars() {
        if used + c.len_utf8() > room {
            out.push_str("\r\n ");
            room = 69;
            used = 0;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

/// Adds the signature of a JAR file: a list of all files with their hashes, a list of the hashes of its lines, and the signature of that.
pub(super) fn sign_jar(
    zip: &mut Zip,
    files: &[(String, Vec<u8>)],
    signer: &Signer,
    has_newer: bool,
) -> Result<(), Error> {
    let hash = |data: &[u8]| base64(&sha256(data));
    let mut head = String::new();
    line(&mut head, "Manifest-Version", "1.0");
    line(&mut head, "Created-By", "Mosaic");
    head.push_str("\r\n");
    let (mut manifest, mut sections) = (head, String::new());
    for (name, data) in files {
        let mut section = String::new();
        line(&mut section, "Name", name);
        line(&mut section, "SHA-256-Digest", &hash(data));
        section.push_str("\r\n");
        line(&mut sections, "Name", name);
        line(&mut sections, "SHA-256-Digest", &hash(section.as_bytes()));
        sections.push_str("\r\n");
        manifest.push_str(&section);
    }
    let mut list = String::new();
    line(&mut list, "Signature-Version", "1.0");
    line(&mut list, "Created-By", "Mosaic");
    line(
        &mut list,
        "SHA-256-Digest-Manifest",
        &hash(manifest.as_bytes()),
    );
    if has_newer {
        // Removing the newer signature doesn't make the package an old one.
        line(&mut list, "X-Android-APK-Signed", "2");
    }
    list.push_str("\r\n");
    list.push_str(&sections);

    let certificate = Certificate::read(&signer.certificates[0]);
    let certificate = certificate.ok_or_else(|| Error::Key("has a damaged certificate".into()))?;
    let sha = der::sequence(&[der::SHA256.to_vec(), der::NULL.to_vec()]);
    let who = der::sequence(&[
        der::integer(&[1]),
        der::sequence(&[certificate.issuer.to_vec(), certificate.number.to_vec()]),
        sha.clone(),
        der::sequence(&[der::RSA.to_vec(), der::NULL.to_vec()]),
        der::tagged(4, &signer.key.sign(list.as_bytes())?),
    ]);
    let signed = der::sequence(&[
        der::integer(&[1]),
        der::tagged(0x31, &sha),
        der::sequence(&[der::DATA.to_vec()]),
        der::tagged(0xa0, &signer.certificates.concat()),
        der::tagged(0x31, &who),
    ]);
    let block = der::sequence(&[der::SIGNED_DATA.to_vec(), der::tagged(0xa0, &signed)]);
    zip.add("META-INF/MANIFEST.MF", manifest.as_bytes(), Pack::Small);
    zip.add("META-INF/MOSAIC.SF", list.as_bytes(), Pack::Small);
    zip.add("META-INF/MOSAIC.RSA", &block, Pack::Small);
    Ok(())
}

/// Parts with their sizes in front.
fn sized(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        out.extend((part.len() as u32).to_le_bytes());
        out.extend(part);
    }
    out
}

/// Finishes the file with version 2 of Android's signature, which covers every byte of it. `None` when it is too large or has too many files.
pub(super) fn sign_package(mut zip: Zip, signer: &Signer) -> Result<Option<Vec<u8>>, Error> {
    if !zip.is_good() {
        return Ok(None);
    }
    // RSA with SHA-256 as in PKCS #1.
    const ALGORITHM: u32 = 0x0103;
    // The block begins at a page, so that the files can be checked page by page.
    zip.files.resize(zip.files.len().next_multiple_of(4096), 0);
    let start = zip.files.len();
    let mut hashes = Vec::new();
    let mut count = 0u32;
    for section in [&zip.files, &zip.directory, &zip.end(start)] {
        for piece in section.chunks(1 << 20) {
            let mut data = vec![0xa5];
            data.extend((piece.len() as u32).to_le_bytes());
            data.extend(piece);
            hashes.extend(sha256(&data));
            count += 1;
        }
    }
    let mut all = vec![0x5a];
    all.extend(count.to_le_bytes());
    all.extend(hashes);
    let algorithm = ALGORITHM.to_le_bytes().to_vec();
    let digest = [algorithm.clone(), sized(&[sha256(&all).to_vec()])].concat();
    let signed = sized(&[
        sized(&[digest]),
        sized(&signer.certificates),
        // Further attributes.
        Vec::new(),
    ]);
    let signature = [algorithm, sized(&[signer.key.sign(&signed)?])].concat();
    let one = sized(&[signed, sized(&[signature]), signer.key.public()]);
    let value = sized(&[sized(&[one])]);

    let mut pairs = (value.len() as u64 + 4).to_le_bytes().to_vec();
    pairs.extend(0x7109_871au32.to_le_bytes());
    pairs.extend(value);
    let size = (pairs.len() as u64 + 24).to_le_bytes();
    let mut out = zip.files.clone();
    out.extend(size);
    out.extend(pairs);
    out.extend(size);
    out.extend(b"APK Sig Block 42");
    let end = zip.end(out.len());
    out.extend(zip.directory);
    out.extend(end);
    Ok((out.len() < i32::MAX as usize).then_some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_folded() {
        let mut out = String::new();
        line(&mut out, "Name", &"ä".repeat(100));
        assert!(out.split("\r\n").all(|l| l.len() <= 72));
        assert_eq!(
            out.replace("\r\n ", ""),
            format!("Name: {}\r\n", "ä".repeat(100))
        );
    }

    #[test]
    fn builds_at_the_same_time_share_one_test_key() {
        let folder = crate::tool::Folder::new().unwrap();
        let path = folder.path().join("new/key.pem");
        let make = || Signer::test(&path).unwrap().certificates;
        let all: Vec<_> = std::thread::scope(|scope| {
            let threads = [(); 4].map(|()| scope.spawn(make));
            threads.map(|t| t.join().unwrap()).into()
        });
        assert!(all.windows(2).all(|two| two[0] == two[1]));
        assert_eq!(
            std::fs::read_dir(folder.path().join("new"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn a_test_key_is_kept_and_stays_secret() {
        let folder = std::env::temp_dir().join(format!("mosaic-bundle-key-{}", std::process::id()));
        let path = folder.join("deep/key.pem");
        let first = Signer::test(&path).unwrap();
        let again = Signer::test(&path).unwrap();
        assert_eq!(first.certificates, again.certificates);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        // No error says anything from the file.
        let secret = text.lines().nth(5).unwrap();
        for wrong in [
            text.replace("BEGIN PRIVATE", "BEGIN ENCRYPTED PRIVATE"),
            text.replace("CERTIFICATE", "OTHER"),
            text.replacen('M', "?", 1),
            text.replacen("MII", "AAA", 1),
        ] {
            let error = Signer::parse(&wrong).unwrap_err();
            assert!(!error.contains(secret));
        }
    }

    #[test]
    fn messages_say_which_file_and_what_to_do() {
        let folder = crate::tool::Folder::new().unwrap();
        let path = folder.path().join("my key.pem");
        let units: Vec<u8> = "\u{feff}-----BEGIN"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        for (data, wanted) in [
            (&b""[..], "BEGIN PRIVATE KEY"),
            (
                b"-----BEGIN EC PRIVATE KEY-----\nSECRET\n-----END EC PRIVATE KEY-----",
                "KEYSTORE",
            ),
            (
                b"-----BEGIN PRIVATE KEY-----\nSECRET\n-----END PRIVATE KEY-----",
                "RSA",
            ),
            (b"0\x82\x0a\xf0SECRET", "KEYSTORE"),
            (&units, "UTF-8"),
        ] {
            std::fs::write(&path, data).unwrap();
            let error = Signer::read(&path).unwrap_err().to_string();
            let test = Signer::test(&path).unwrap_err().to_string();
            assert!(
                test.starts_with(&error) && test.contains("delete"),
                "{test}"
            );
            assert!(
                error.contains("my key.pem") && error.contains(wanted),
                "{error}"
            );
            assert!(!error.contains("SECRET"), "{error}");
        }
    }
}
