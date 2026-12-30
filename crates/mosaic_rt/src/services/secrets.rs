//! Texts that the system keeps for the program, as `vault` in `std/core/secrets.mos` asks for them. [`mosaic_secrets`] has the places.
//!
//! A program without the service calls none of these functions, so nothing of them is linked with it, but the question in [`crate::stop::told`]
//! whether there is something to hide.

use std::sync::{Mutex, PoisonError};

use mosaic_secrets::{Ask, Kept, Told};
#[cfg(not(target_family = "wasm"))]
use mosaic_secrets::{Owner, Vault};

use crate::abi::{Op, SecretTold, TextRef};
use crate::core::{borrow, give_new};
use crate::ops::{Answer, Arrival, Give, Ticket, arrive, done};
use crate::runtime::with;

/// What the program has given to the system or has got from it.
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// From now on nothing that is printed or told when the program stops has this text in it.
fn keep(text: &str) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.get_or_insert_default().add(text);
    let _ = crate::stop::HIDE.set(hide);
}

fn hide(line: &str) -> String {
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    match &*kept {
        Some(kept) => kept.secrets().hide(line).into_owned(),
        None => line.to_owned(),
    }
}

#[cfg(not(target_family = "wasm"))]
static VAULT: Mutex<Option<Vault>> = Mutex::new(None);

#[cfg(not(target_family = "wasm"))]
fn vault() -> Vault {
    let app = with(|rt| rt.app);
    // SAFETY: the program has C strings there, or null.
    let (id, name) = unsafe { (crate::abi::c_text(app.id), crate::abi::c_text(app.name)) };
    let data = std::env::var_os("MOSAIC_DATA").filter(|data| !data.is_empty());
    #[cfg_attr(target_os = "android", allow(unused_variables))]
    let owner = Owner {
        // Who gives a program another folder wants its own things to stay as they are.
        id: match data {
            Some(data) => format!("{id} in {}", data.to_string_lossy()),
            None => id.to_owned(),
        },
        name: name.to_owned(),
        folder: super::folder::of_app().unwrap_or_default(),
    };
    #[cfg(target_os = "android")]
    return super::keystore::vault();
    #[cfg(not(target_os = "android"))]
    Vault::new(owner)
}

fn ask(op: *mut Op, name: TextRef, ask: Ask) {
    // SAFETY: the callers below promise that it is a string of the program.
    let name = unsafe { borrow(name) };
    let ticket = with(|rt| rt.ops.add(op));
    #[cfg(feature = "test")]
    if crate::testing::is_running() {
        return tell(ticket, crate::testing::secret(name, ask));
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = (name, ask);
        crate::stop::warn(
            "secrets.unsupported",
            "a page has no place that only it can read, so nothing is kept. A cookie with `HttpOnly` is one for the server",
        );
        tell(ticket, Told::Unsupported);
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let mut place = VAULT.lock().unwrap_or_else(PoisonError::into_inner);
        let place = place.get_or_insert_with(vault);
        place.ask(name, ask, move |told| tell(ticket, told));
    }
}

/// On any thread.
fn tell(ticket: Ticket, told: Told) {
    let give = Give(Box::new(move |op| give(op, &told)));
    arrive(Arrival::Answer(ticket, Answer::Other(give)));
}

fn give(op: *mut Op, told: &Told) {
    let (what, text) = match told {
        Told::Done => (0, ""),
        Told::Text(text) => {
            keep(text);
            (1, text.as_str())
        }
        Told::Nothing => (2, ""),
        Told::Unsupported => (3, ""),
        Told::Locked => (4, ""),
        Told::Refused => (5, ""),
        Told::Failed(why) => (6, why.as_str()),
    };
    let text = give_new(text);
    done(op, SecretTold { what, text });
}

/// `vault.get`
///
/// # Safety
/// `name` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_secrets_get(op: *mut Op, name: TextRef) {
    ask(op, name, Ask::Get);
}

/// `vault.set`
///
/// # Safety
/// `name` and `value` are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_secrets_set(op: *mut Op, name: TextRef, value: TextRef) {
    // SAFETY: the caller promises it.
    let value = unsafe { borrow(value) };
    // Also if it can't be kept: the program still has it.
    keep(value);
    ask(op, name, Ask::Set(value.to_owned()));
}

/// `vault.remove`
///
/// # Safety
/// `name` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_secrets_remove(op: *mut Op, name: TextRef) {
    ask(op, name, Ask::Remove);
}

/// `random.fresh`. It is here because nobody else may read what it gives.
#[unsafe(no_mangle)]
pub extern "C" fn mos_random_fresh(bytes: i32) -> TextRef {
    let bytes = usize::try_from(bytes).unwrap_or(0);
    #[cfg(not(target_family = "wasm"))]
    let secret = mosaic_secrets::fresh(bytes)
        .unwrap_or_else(|| crate::stop::stop("panic", "the system gives no random numbers"));
    #[cfg(target_family = "wasm")]
    let secret = {
        let data: Vec<u8> = (0..bytes.div_ceil(8))
            .flat_map(|_| crate::front::web::random().to_le_bytes())
            .take(bytes)
            .collect();
        mosaic_secrets::in_address(&data)
    };
    keep(&secret);
    give_new(&secret)
}
