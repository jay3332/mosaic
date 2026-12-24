//! What a program in Mosaic gives to functions in Rust, and what they give back. `foreign.h` describes the bytes.

use std::borrow::Cow;
use std::fmt::Display;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// `mos_answer`
#[repr(C)]
pub struct Answer {
    at: *const u8,
    count: usize,
    room: usize,
    free: Option<extern "C" fn(&mut Answer)>,
    state: u32,
}

const GIVEN: u32 = 0;
const FAILED: u32 = 1;

impl Answer {
    fn set(&mut self, state: u32, bytes: Vec<u8>) {
        let mut bytes = std::mem::ManuallyDrop::new(bytes);
        *self = Self { at: bytes.as_mut_ptr(), count: bytes.len(), room: bytes.capacity(), free: Some(free), state };
    }
}

extern "C" fn free(answer: &mut Answer) {
    // SAFETY: `set` took these from a `Vec`, and the program calls this once.
    drop(unsafe { Vec::from_raw_parts(answer.at.cast_mut(), answer.count, answer.room) });
}

/// Calls a function and packs what it gives.
pub fn answer<T, R: Give<T>>(to: &mut Answer, run: impl FnOnce() -> R) {
    let result = catch_unwind(AssertUnwindSafe(|| packed(run())));
    finish(to, result);
}

/// The same for a declared `Result<T, string>`, whose error can be anything that can be shown.
pub fn answer_result<T, R: Give<T>, E: Display>(to: &mut Answer, run: impl FnOnce() -> Result<R, E>) {
    let result = catch_unwind(AssertUnwindSafe(|| run().map(packed).map_err(|e| e.to_string())));
    match result {
        Ok(Err(message)) => to.set(FAILED, message.into_bytes()),
        Ok(Ok(bytes)) => to.set(GIVEN, bytes),
        Err(panic) => finish(to, Err(panic)),
    }
}

fn packed<T, R: Give<T>>(result: R) -> Vec<u8> {
    let mut bytes = Vec::new();
    put::<T, R>(result, &mut bytes);
    bytes
}

fn finish(to: &mut Answer, result: std::thread::Result<Vec<u8>>) {
    match result {
        Ok(bytes) => to.set(GIVEN, bytes),
        Err(panic) => {
            let message = panic.downcast_ref::<&str>().map(|text| (*text).to_owned()).or_else(|| panic.downcast_ref::<String>().cloned());
            to.set(FAILED, message.unwrap_or_else(|| "panicked".to_owned()).into_bytes());
        }
    }
}

/// The arguments of a call.
pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    /// # Safety
    /// The program gives a block with so many bytes, which stays as it is for the length of the call.
    pub unsafe fn new(at: *const u8, count: usize) -> Self {
        Self(if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(at, count) } })
    }

    /// The next value.
    pub fn take<T: Take<'a>>(&mut self) -> T {
        T::take(self)
    }

    fn bytes(&mut self, count: usize) -> &'a [u8] {
        let (bytes, rest) = self.0.split_at(count);
        self.0 = rest;
        bytes
    }

    fn count(&mut self) -> usize {
        self.take::<u32>() as usize
    }
}

/// What a program can give.
pub trait Take<'a>: Sized {
    fn take(from: &mut Reader<'a>) -> Self;
}

/// What a program can take when `T` is declared: only what is the same in Rust.
pub trait Give<T>: Sized {
    fn give(self, to: &mut Vec<u8>);
    fn give_all(items: Vec<Self>, to: &mut Vec<u8>) {
        items.into_iter().for_each(|item| item.give(to));
    }
}

/// Packs a value as a `T`.
pub fn put<T, R: Give<T>>(value: R, to: &mut Vec<u8>) {
    value.give(to);
}

fn give_count(count: usize, to: &mut Vec<u8>) {
    let count = u32::try_from(count).expect("a list or text with less than 4 GB");
    to.extend_from_slice(&count.to_ne_bytes());
}

macro_rules! numbers {
    ($($number:ty)*) => {
        $(
            impl Take<'_> for $number {
                fn take(from: &mut Reader<'_>) -> Self {
                    Self::from_ne_bytes(from.bytes(size_of::<Self>()).try_into().expect("as many bytes"))
                }
            }
            impl Give<$number> for $number {
                fn give(self, to: &mut Vec<u8>) {
                    to.extend_from_slice(&self.to_ne_bytes());
                }
                fn give_all(items: Vec<Self>, to: &mut Vec<u8>) {
                    // SAFETY: a number has no gaps, so all of its bytes can be read.
                    to.extend_from_slice(unsafe { std::slice::from_raw_parts(items.as_ptr().cast(), size_of_val(items.as_slice())) });
                }
            }
        )*
    };
}
numbers! { i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 }

impl Take<'_> for bool {
    fn take(from: &mut Reader<'_>) -> Self {
        from.take::<u8>() != 0
    }
}
impl Give<bool> for bool {
    fn give(self, to: &mut Vec<u8>) {
        to.push(u8::from(self));
    }
}

impl Take<'_> for char {
    fn take(from: &mut Reader<'_>) -> Self {
        char::from_u32(from.take()).expect("a character")
    }
}
impl Give<char> for char {
    fn give(self, to: &mut Vec<u8>) {
        put::<u32, _>(u32::from(self), to);
    }
}

impl<'a> Take<'a> for &'a [u8] {
    fn take(from: &mut Reader<'a>) -> Self {
        let count = from.count();
        from.bytes(count)
    }
}
impl<'a> Take<'a> for &'a str {
    fn take(from: &mut Reader<'a>) -> Self {
        // SAFETY: texts of a program are always UTF-8.
        unsafe { std::str::from_utf8_unchecked(from.take()) }
    }
}
impl Take<'_> for String {
    fn take(from: &mut Reader<'_>) -> Self {
        from.take::<&str>().to_owned()
    }
}
impl Give<String> for &str {
    fn give(self, to: &mut Vec<u8>) {
        give_count(self.len(), to);
        to.extend_from_slice(self.as_bytes());
    }
}
impl Give<String> for String {
    fn give(self, to: &mut Vec<u8>) {
        put::<String, _>(self.as_str(), to);
    }
}
impl Give<String> for Cow<'_, str> {
    fn give(self, to: &mut Vec<u8>) {
        put::<String, _>(&*self, to);
    }
}

impl<'a, T: Take<'a>> Take<'a> for Vec<T> {
    fn take(from: &mut Reader<'a>) -> Self {
        (0..from.count()).map(|_| from.take()).collect()
    }
}
impl<T, R: Give<T>> Give<Vec<T>> for Vec<R> {
    fn give(self, to: &mut Vec<u8>) {
        give_count(self.len(), to);
        R::give_all(self, to);
    }
}
impl<T, R: Give<T> + Clone> Give<Vec<T>> for &[R] {
    fn give(self, to: &mut Vec<u8>) {
        put::<Vec<T>, _>(self.to_vec(), to);
    }
}

impl<'a, T: Take<'a>> Take<'a> for Option<T> {
    fn take(from: &mut Reader<'a>) -> Self {
        from.take::<bool>().then(|| from.take())
    }
}
impl<T, R: Give<T>> Give<Option<T>> for Option<R> {
    fn give(self, to: &mut Vec<u8>) {
        put::<bool, _>(self.is_some(), to);
        if let Some(value) = self {
            put::<T, R>(value, to);
        }
    }
}

impl Give<()> for () {
    fn give(self, _: &mut Vec<u8>) {}
}

macro_rules! tuples {
    ($(($($part:ident $result:ident $at:tt)*))*) => {
        $(
            impl<'a, $($part: Take<'a>),*> Take<'a> for ($($part,)*) {
                fn take(from: &mut Reader<'a>) -> Self {
                    ($($part::take(from),)*)
                }
            }
            impl<$($part, $result: Give<$part>),*> Give<($($part,)*)> for ($($result,)*) {
                fn give(self, to: &mut Vec<u8>) {
                    $(put::<$part, $result>(self.$at, to);)*
                }
            }
        )*
    };
}
tuples! {
    (A RA 0)
    (A RA 0 B RB 1)
    (A RA 0 B RB 1 C RC 2)
    (A RA 0 B RB 1 C RC 2 D RD 3)
    (A RA 0 B RB 1 C RC 2 D RD 3 E RE 4)
    (A RA 0 B RB 1 C RC 2 D RD 3 E RE 4 F RF 5)
    (A RA 0 B RB 1 C RC 2 D RD 3 E RE 4 F RF 5 G RG 6)
    (A RA 0 B RB 1 C RC 2 D RD 3 E RE 4 F RF 5 G RG 6 H RH 7)
}

/// A value that stays in Rust. The program has its address.
pub struct Handle<T>(PhantomData<T>);

impl<T> Give<Handle<T>> for T {
    fn give(self, to: &mut Vec<u8>) {
        to.extend_from_slice(&(Box::into_raw(Box::new(self)) as usize).to_ne_bytes());
    }
}

fn address<T>(from: &mut Reader<'_>) -> *mut T {
    usize::from_ne_bytes(from.bytes(size_of::<usize>()).try_into().expect("as many bytes")) as *mut T
}

impl<'a, T> Take<'a> for &'a T {
    fn take(from: &mut Reader<'a>) -> Self {
        // SAFETY: the program only gives addresses of `Handle`s of this type that aren't closed, and keeps them for the length of the call.
        unsafe { &*address(from) }
    }
}

/// For the function that closes a handle.
impl<T> Take<'_> for Box<T> {
    fn take(from: &mut Reader<'_>) -> Self {
        // SAFETY: as above, and the program never gives this address again.
        unsafe { Box::from_raw(address(from)) }
    }
}

/// Ends a handle: gives the value to the function that closes it.
///
/// # Safety
/// The address is one that `Handle<T>` gave, and nobody uses it again.
pub unsafe fn close<T, R>(handle: *mut std::ffi::c_void, run: impl FnOnce(T) -> R) {
    let value = unsafe { Box::from_raw(handle.cast::<T>()) };
    // There is nobody left who could be told about a panic.
    _ = catch_unwind(AssertUnwindSafe(|| _ = run(*value)));
}
