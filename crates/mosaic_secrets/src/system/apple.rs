//! The keychain of macOS and iOS.
//!
//! On macOS it is the one in a file, because the other one is only for apps with a provisioning profile. An app that has one can use that with
//! `kSecUseDataProtectionKeychain` in [`Place::query`], which everything here goes through.

use std::ffi::{c_long, c_uchar, c_void};
use std::ptr::{null, null_mut};

use crate::{Ask, Owner, Told};

type Ref = *const c_void;
type Status = i32;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFBooleanTrue: Ref;
    fn CFRelease(of: Ref);
    fn CFDictionaryCreateMutable(
        allocator: Ref,
        capacity: c_long,
        keys: *const c_void,
        values: *const c_void,
    ) -> *mut c_void;
    fn CFDictionarySetValue(of: *mut c_void, key: Ref, value: Ref);
    fn CFDataCreate(allocator: Ref, bytes: *const c_uchar, length: c_long) -> Ref;
    fn CFDataGetLength(of: Ref) -> c_long;
    fn CFDataGetBytePtr(of: Ref) -> *const c_uchar;
    fn CFStringCreateWithBytes(
        allocator: Ref,
        bytes: *const c_uchar,
        length: c_long,
        encoding: u32,
        is_external: c_uchar,
    ) -> Ref;
    fn CFStringCreateExternalRepresentation(
        allocator: Ref,
        text: Ref,
        encoding: u32,
        loss: c_uchar,
    ) -> Ref;
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: Ref;
    static kSecClassGenericPassword: Ref;
    static kSecAttrService: Ref;
    static kSecAttrAccount: Ref;
    static kSecAttrLabel: Ref;
    static kSecValueData: Ref;
    static kSecReturnData: Ref;
    #[cfg(target_os = "ios")]
    static kSecAttrAccessible: Ref;
    #[cfg(target_os = "ios")]
    static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: Ref;
    fn SecItemAdd(attributes: Ref, result: *mut Ref) -> Status;
    fn SecItemCopyMatching(query: Ref, result: *mut Ref) -> Status;
    fn SecItemUpdate(query: Ref, changes: Ref) -> Status;
    fn SecItemDelete(query: Ref) -> Status;
    fn SecCopyErrorMessageString(status: Status, reserved: *mut c_void) -> Ref;
}

const UTF8: u32 = 0x0800_0100;

const DONE: Status = 0;
const USER_CANCELED: Status = -128;
const NOT_AVAILABLE: Status = -25291;
const AUTH_FAILED: Status = -25293;
const NO_SUCH_KEYCHAIN: Status = -25294;
const DUPLICATE: Status = -25299;
const NOT_FOUND: Status = -25300;
const NO_DEFAULT_KEYCHAIN: Status = -25307;
const INTERACTION_NOT_ALLOWED: Status = -25308;

/// What is kept for an empty text. Empty data has no address, and for the keychain in a file that means that the data doesn't change: it says
/// that all went well, and the old secret is still there. This byte is in no text in UTF-8.
///
/// <https://developer.apple.com/documentation/security/seckeychainitemmodifycontent(_:_:_:_:)>: "Pass `NULL` if you do not need to modify the data."
const EMPTY: &[u8] = &[0xff];

fn kept(text: &str) -> &[u8] {
    match text {
        "" => EMPTY,
        text => text.as_bytes(),
    }
}

fn read(kept: Vec<u8>) -> Told {
    if kept == EMPTY {
        return Told::Text(String::new());
    }
    match String::from_utf8(kept) {
        Ok(text) => Told::Text(text),
        Err(_) => Told::Failed("the secret is no text".to_owned()),
    }
}

/// Something of Core Foundation that belongs to us.
struct Own(Ref);

impl Own {
    fn text(text: &str) -> Self {
        // SAFETY: it copies so many bytes.
        Self(unsafe {
            CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as c_long, UTF8, 0)
        })
    }

    fn data(bytes: &[u8]) -> Self {
        // SAFETY: as above.
        Self(unsafe { CFDataCreate(null(), bytes.as_ptr(), bytes.len() as c_long) })
    }

    /// The bytes of some data.
    fn bytes(&self) -> Vec<u8> {
        if self.0.is_null() {
            return Vec::new();
        }
        // SAFETY: it is data, which stays as it is while we have it.
        unsafe {
            let length = CFDataGetLength(self.0) as usize;
            match CFDataGetBytePtr(self.0) {
                start if start.is_null() => Vec::new(),
                start => std::slice::from_raw_parts(start, length).to_vec(),
            }
        }
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: it is given back once.
            unsafe { CFRelease(self.0) }
        }
    }
}

/// A dictionary for the functions of the keychain. It keeps what is put into it.
struct Dictionary(Own);

impl Dictionary {
    fn new() -> Self {
        // SAFETY: both are tables of the system for values such as ours.
        Self(Own(unsafe {
            CFDictionaryCreateMutable(
                null(),
                0,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        }))
    }

    /// # Safety
    /// `key` and `value` are constants of the system, or belong to somebody for as long as this takes.
    unsafe fn set(&mut self, key: Ref, value: Ref) {
        if !value.is_null() {
            // SAFETY: the caller promises it, and nobody else has the dictionary.
            unsafe { CFDictionarySetValue(self.0.0.cast_mut(), key, value) }
        }
    }
}

pub(crate) struct Place {
    owner: Owner,
}

impl Place {
    pub fn new(owner: Owner) -> Self {
        Self { owner }
    }

    pub fn ask(&mut self, name: &str, ask: Ask) -> Told {
        match ask {
            Ask::Get => self.get(name),
            Ask::Set(text) => self.set(name, &text),
            Ask::Remove => {
                // SAFETY: the query is there until it returns.
                let status = unsafe { SecItemDelete(self.query(name).0.0) };
                match status {
                    DONE | NOT_FOUND => Told::Done,
                    status => problem(status),
                }
            }
        }
    }

    /// Which one it is.
    fn query(&self, name: &str) -> Dictionary {
        let mut query = Dictionary::new();
        // SAFETY: all of these are constants, or live until the end of the block.
        unsafe {
            query.set(kSecClass, kSecClassGenericPassword);
            query.set(kSecAttrService, Own::text(&self.owner.id).0);
            query.set(kSecAttrAccount, Own::text(name).0);
        }
        query
    }

    fn get(&self, name: &str) -> Told {
        let mut query = self.query(name);
        let mut found = null();
        // SAFETY: the query is there until it returns, and what is found belongs to us.
        let (status, found) = unsafe {
            query.set(kSecReturnData, kCFBooleanTrue);
            let status = SecItemCopyMatching(query.0.0, &raw mut found);
            (status, Own(found))
        };
        match status {
            DONE => read(found.bytes()),
            NOT_FOUND => Told::Nothing,
            status => problem(status),
        }
    }

    fn set(&self, name: &str, text: &str) -> Told {
        let data = Own::data(kept(text));
        // Twice, because the same program may run a second time and do the same.
        for _ in 0..2 {
            match self.update(name, &data) {
                NOT_FOUND => {}
                DONE => return Told::Done,
                status => return problem(status),
            }
            match self.add(name, &data) {
                DUPLICATE => {}
                DONE => return Told::Done,
                status => return problem(status),
            }
        }
        problem(DUPLICATE)
    }

    fn update(&self, name: &str, data: &Own) -> Status {
        let mut changes = Dictionary::new();
        // SAFETY: both dictionaries are there until it returns.
        unsafe {
            changes.set(kSecValueData, data.0);
            SecItemUpdate(self.query(name).0.0, changes.0.0)
        }
    }

    fn add(&self, name: &str, data: &Own) -> Status {
        let mut item = self.query(name);
        let label = Own::text(&format!("{}: {name}", self.owner.name));
        // SAFETY: the dictionary is there until it returns, and nobody wants the item back.
        unsafe {
            item.set(kSecAttrLabel, label.0);
            item.set(kSecValueData, data.0);
            #[cfg(target_os = "ios")]
            item.set(
                kSecAttrAccessible,
                kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            );
            SecItemAdd(item.0.0, null_mut())
        }
    }
}

fn problem(status: Status) -> Told {
    match status {
        USER_CANCELED | AUTH_FAILED => Told::Refused,
        INTERACTION_NOT_ALLOWED => Told::Locked,
        NOT_AVAILABLE | NO_SUCH_KEYCHAIN | NO_DEFAULT_KEYCHAIN => Told::Unsupported,
        status => {
            // SAFETY: both functions give something that belongs to us, or null.
            let text = unsafe {
                let text = Own(SecCopyErrorMessageString(status, null_mut()));
                match text.0.is_null() {
                    true => Vec::new(),
                    false => Own(CFStringCreateExternalRepresentation(
                        null(),
                        text.0,
                        UTF8,
                        b'?',
                    ))
                    .bytes(),
                }
            };
            Told::Failed(match String::from_utf8(text) {
                Ok(text) if !text.is_empty() => format!("the keychain says: {text} ({status})"),
                _ => format!("the keychain says {status}"),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_text_is_kept_as_nothing() {
        for text in ["", "a", "ü"] {
            assert!(!kept(text).is_empty());
            assert!(read(kept(text).to_vec()) == Told::Text(text.into()));
        }
        assert!(matches!(read(vec![0xff, 0xff]), Told::Failed(_)));
    }

    #[test]
    fn problems_are_told_apart() {
        assert!(problem(USER_CANCELED) == Told::Refused);
        assert!(problem(INTERACTION_NOT_ALLOWED) == Told::Locked);
        assert!(problem(NO_DEFAULT_KEYCHAIN) == Told::Unsupported);
        let Told::Failed(text) = problem(-50) else {
            panic!("a parameter that is wrong is a failure");
        };
        assert!(text.contains("-50"), "{text}");
    }
}
