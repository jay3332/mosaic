//! What the WebAssembly module exports. It imports nothing.
//!
//! 1. `request(length)` gives the address of a room for the request, which is written there as UTF-8.
//! 2. `call()` answers it, and gives the address of the answer, also in UTF-8.
//! 3. `answer_length()` says how long that is. It stays there until the next `request`.
//!
//! When `call` stops with an error of WebAssembly, `stopped()` gives the address of the reason, and `stopped_length()` how
//! long it is: 0 if there was no time to write one, as when the stack is full. After that, only a new instance is any good.
//!
//! The memory can grow in each of these calls, so a view of it has to be made again after every one.

use std::cell::{Cell, RefCell};
use std::panic;

use crate::Play;

thread_local! {
    static PLAY: RefCell<Play> = RefCell::default();
    static REQUEST: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ANSWER: RefCell<String> = const { RefCell::new(String::new()) };
    static REASON: Cell<&'static str> = const { Cell::new("") };
}

/// Makes room for a request.
#[allow(unsafe_code)] // Only for the name. There is no other export with it.
#[unsafe(no_mangle)]
extern "C" fn request(length: usize) -> *mut u8 {
    // The last answer isn't needed any more, and this one can be as large.
    ANSWER.take();
    REQUEST.with_borrow_mut(|request| {
        request.clear();
        request.resize(length, 0);
        request.as_mut_ptr()
    })
}

/// Answers the request that is in the room.
#[allow(unsafe_code)] // As above.
#[unsafe(no_mangle)]
extern "C" fn call() -> *const u8 {
    panic::set_hook(Box::new(|info| REASON.set(info.to_string().leak())));
    let request = String::from_utf8(REQUEST.take());
    let request =
        request.unwrap_or_else(|bad| String::from_utf8_lossy(bad.as_bytes()).into_owned());
    let answer = PLAY.with_borrow_mut(|play| play.ask(&request));
    ANSWER.with_borrow_mut(|room| {
        *room = answer;
        room.as_ptr()
    })
}

/// How many bytes the answer has.
#[allow(unsafe_code)] // As above.
#[unsafe(no_mangle)]
extern "C" fn answer_length() -> usize {
    ANSWER.with_borrow(String::len)
}

/// Why the last call stopped.
#[allow(unsafe_code)] // As above.
#[unsafe(no_mangle)]
extern "C" fn stopped() -> *const u8 {
    REASON.get().as_ptr()
}

/// How many bytes that has.
#[allow(unsafe_code)] // As above.
#[unsafe(no_mangle)]
extern "C" fn stopped_length() -> usize {
    REASON.get().len()
}

/// The address of the picture after a `frame`. How large it is stands in the answer. It is there until the next `call`.
#[cfg(feature = "show")]
#[allow(unsafe_code)] // As above.
#[unsafe(no_mangle)]
extern "C" fn picture() -> *const u8 {
    PLAY.with_borrow(|play| play.picture().as_ptr())
}
