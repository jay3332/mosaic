//! Windows encrypts for the person who is signed in, with `CryptProtectData`. The Credential Manager takes at most 2,560 bytes.

use std::ptr::{null, null_mut};
use std::{io, slice};

use windows_sys::Win32::Foundation::{ERROR_PASSWORD_RESTRICTION, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

use crate::sealed::{Problem, Seal, SealedFile};
use crate::{Ask, Owner, Told};

pub(crate) struct Place(SealedFile<Protected>);

impl Place {
    pub fn new(owner: Owner) -> Self {
        Self(SealedFile::new(&owner.folder, Protected))
    }

    pub fn ask(&mut self, name: &str, ask: Ask) -> Told {
        self.0.ask(name, ask)
    }
}

struct Protected;

impl Seal for Protected {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, Problem> {
        changed(plain, |from, to| {
            // SAFETY: both are valid until it returns, and the rest may be null.
            unsafe {
                CryptProtectData(
                    from,
                    null(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    to,
                )
            }
        })
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, Problem> {
        changed(sealed, |from, to| {
            // SAFETY: as above.
            unsafe {
                CryptUnprotectData(
                    from,
                    null_mut(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    to,
                )
            }
        })
    }
}

fn changed(
    bytes: &[u8],
    change: impl FnOnce(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> i32,
) -> Result<Vec<u8>, Problem> {
    let from = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(|_| Problem::Failed("too many bytes".into()))?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut to = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    if change(&raw const from, &raw mut to) == 0 {
        let why = io::Error::last_os_error();
        // It would have to ask, and may not.
        return Err(match why.raw_os_error() {
            Some(code) if code as u32 == ERROR_PASSWORD_RESTRICTION => Problem::Locked,
            _ => Problem::Failed(why.to_string()),
        });
    }
    // SAFETY: it has made so many bytes there, which are given back once.
    unsafe {
        let made = slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(to.pbData.cast());
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_can_be_opened() {
        let long = vec![7; 100_000];
        for plain in [&b"tok_4f9a81"[..], &long] {
            let sealed = Protected.seal(plain).ok().expect("it is encrypted");
            assert!(!sealed.windows(6).any(|part| part == b"4f9a81"));
            assert_eq!(Protected.open(&sealed).ok().expect("it opens"), plain);
        }
        assert!(Protected.open(b"something else").is_err());
    }
}
