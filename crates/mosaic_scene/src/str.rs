//! The text type shared by programs and the scene.

use std::alloc::{Layout, alloc, dealloc, handle_alloc_error};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::mem::size_of;
use std::ops::Deref;
use std::ptr::NonNull;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// What precedes the bytes of a [`Str`]. Compiled programs read it directly, so its layout is part of the C interface.
#[repr(C)]
pub struct StrHeader {
    /// How many owners there are: see [`keep`].
    count: AtomicU32,
    /// Length in bytes.
    bytes: u32,
    /// Length in characters (Unicode scalar values).
    chars: u32,
}

/// The count of text that lives as long as the program, which is never counted or freed.
pub const STATIC: u32 = u32::MAX;

/// The bit in the count of a block that several threads know. The others belong to one thread, which counts without waiting for anybody.
pub const MARKED: u32 = 1 << 31;

/// Adds an owner to a counted block of a program or of the scene: `mos_keep`.
pub fn keep(count: &AtomicU32) {
    match count.load(Ordering::Relaxed) {
        STATIC => {}
        n if n < MARKED => count.store(n + 1, Ordering::Relaxed),
        _ => {
            count.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Takes an owner away: `mos_left`. True when it was the last one, and the caller must free the block.
pub fn left(count: &AtomicU32) -> bool {
    match count.load(Ordering::Relaxed) {
        STATIC => false,
        1 => true,
        n if n < MARKED => {
            count.store(n - 1, Ordering::Relaxed);
            false
        }
        // What other threads did with it is over before it is freed.
        _ => count.fetch_sub(1, Ordering::AcqRel) == MARKED | 1,
    }
}

/// Who allocates the blocks of [`Str`]s: see [`Str::set_memory`].
#[derive(Clone, Copy, Debug)]
pub struct StrMemory {
    /// Gives a block for a header and this many bytes of text, aligned for the header.
    pub take: fn(bytes: u32) -> NonNull<StrHeader>,
    /// Takes back such a block for the same number of bytes, which nothing uses anymore.
    ///
    /// # Safety
    /// The block comes from `take`, or from an owner that allocates in the same way.
    pub give_back: unsafe fn(block: NonNull<StrHeader>, bytes: u32),
}

/// Nothing until [`Str::set_memory`].
static MEMORY: OnceLock<StrMemory> = OnceLock::new();

/// Immutable UTF-8 text with shared ownership in one word.
///
/// Owned by one thread, as programs are. A Mosaic `string` is the same thing in compiled programs, so giving text to the scene copies nothing.
pub struct Str {
    header: NonNull<StrHeader>,
    not_send: PhantomData<*const ()>,
}

/// `StrHeader`s with no bytes after them are all alike.
struct Empty(StrHeader);
static EMPTY: Empty = Empty(StrHeader {
    count: AtomicU32::new(STATIC),
    bytes: 0,
    chars: 0,
});

impl Str {
    /// Lets a compiled program and the scene free each other's text: from now on blocks come from `memory`.
    ///
    /// Must be called before the first text that isn't empty is made, because blocks go back to where new ones come from. False if it was called
    /// before; then nothing changes.
    pub fn set_memory(memory: StrMemory) -> bool {
        MEMORY.set(memory).is_ok()
    }

    /// Copies `text`.
    ///
    /// # Panics
    /// When `text` is 4 GB or longer.
    pub fn new(text: &str) -> Self {
        if text.is_empty() {
            return Self::default();
        }
        let bytes = u32::try_from(text.len()).expect("text is shorter than 4 GB");
        let chars = text.chars().count() as u32;
        let header = Self::take_block(bytes);
        // SAFETY: header and bytes are written before anything reads them, and the bytes start right after the header, inside the block.
        unsafe {
            header.write(StrHeader {
                count: AtomicU32::new(1),
                bytes,
                chars,
            });
            std::ptr::copy_nonoverlapping(
                text.as_ptr(),
                header.add(1).cast::<u8>().as_ptr(),
                text.len(),
            );
        }
        Self {
            header,
            not_send: PhantomData,
        }
    }

    fn take_block(bytes: u32) -> NonNull<StrHeader> {
        if let Some(memory) = MEMORY.get() {
            return (memory.take)(bytes);
        }
        let layout = Self::layout(bytes);
        // SAFETY: the layout has a size above zero.
        let block = unsafe { alloc(layout) };
        NonNull::new(block.cast()).unwrap_or_else(|| handle_alloc_error(layout))
    }

    fn layout(bytes: u32) -> Layout {
        Layout::from_size_align(
            size_of::<StrHeader>() + bytes as usize,
            align_of::<StrHeader>(),
        )
        .expect("fits in memory")
    }

    fn header(&self) -> &StrHeader {
        // SAFETY: `header` points to a valid header for as long as an owner exists, and `self` is one.
        unsafe { self.header.as_ref() }
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        // SAFETY: `bytes` bytes of valid UTF-8 follow the header. They were copied from a `str`, or promised by `from_raw`.
        unsafe {
            let start = self.header.add(1).cast::<u8>().as_ptr();
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(
                start,
                self.header().bytes as usize,
            ))
        }
    }

    /// Number of characters.
    pub fn char_count(&self) -> usize {
        self.header().chars as usize
    }

    /// True when every character is one byte, so that character and byte positions are the same.
    pub fn is_ascii(&self) -> bool {
        self.header().chars == self.header().bytes
    }

    /// True when both are the same allocation.
    pub fn same(&self, other: &Self) -> bool {
        self.header == other.header
    }

    /// Tells this text from others that exist at the same time.
    pub(crate) fn address(&self) -> usize {
        self.header.as_ptr() as usize
    }

    /// Gives up ownership; undo with [`Str::from_raw`].
    pub fn into_raw(self) -> *const StrHeader {
        let raw = self.header.as_ptr();
        std::mem::forget(self);
        raw
    }

    /// Takes ownership.
    ///
    /// # Safety
    /// `raw` comes from [`Str::into_raw`] on this thread, or points to a [`StrHeader`] whose count is [`STATIC`] and
    /// that is followed by as many bytes of valid UTF-8 as it says, all of it unchanged until the program ends. Or it is a block like those
    /// of the [`StrMemory`] that was set, filled in the same way, with an owner that the caller gives up.
    pub unsafe fn from_raw(raw: *const StrHeader) -> Self {
        // SAFETY: the caller promises a pointer to a header, which isn't null.
        Self {
            header: unsafe { NonNull::new_unchecked(raw.cast_mut()) },
            not_send: PhantomData,
        }
    }
}

impl Clone for Str {
    fn clone(&self) -> Self {
        keep(&self.header().count);
        Self {
            header: self.header,
            not_send: PhantomData,
        }
    }
}

impl Drop for Str {
    fn drop(&mut self) {
        if !left(&self.header().count) {
            return;
        }
        let bytes = self.header().bytes;
        // SAFETY: this was the last owner, and `new` or the program took the block from the same place, for as many bytes.
        unsafe {
            match MEMORY.get() {
                Some(memory) => (memory.give_back)(self.header, bytes),
                None => dealloc(self.header.as_ptr().cast(), Self::layout(bytes)),
            }
        }
    }
}

impl Default for Str {
    fn default() -> Self {
        Self {
            header: NonNull::from(&EMPTY.0),
            not_send: PhantomData,
        }
    }
}

impl Deref for Str {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq for Str {
    fn eq(&self, other: &Self) -> bool {
        self.same(other) || self.as_str() == other.as_str()
    }
}
impl Eq for Str {}

impl Hash for Str {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl fmt::Debug for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}

impl fmt::Display for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}

impl From<&str> for Str {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}
impl From<String> for Str {
    fn from(text: String) -> Self {
        Self::new(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_text() {
        for text in ["", "a", "héllo", "日本語", "👩‍👩‍👧"] {
            let s = Str::new(text);
            assert_eq!(s.as_str(), text);
            assert_eq!(s.char_count(), text.chars().count());
            assert_eq!(s.is_ascii(), text.is_ascii());
            assert_eq!(s, Str::from(text.to_owned()));
        }
        assert_eq!(size_of::<Option<Str>>(), size_of::<usize>());
    }

    #[test]
    fn counts_owners() {
        let a = Str::new("shared");
        let b = a.clone();
        assert!(a.same(&b));
        assert_eq!(a.header().count.load(Ordering::Relaxed), 2);
        drop(a);
        assert_eq!(b.header().count.load(Ordering::Relaxed), 1);
        assert_eq!(&*b, "shared");
    }

    #[test]
    fn empty_is_never_counted() {
        let all: Vec<Str> = (0..10).map(|_| Str::default()).collect();
        assert!(all.iter().all(|s| s.same(&Str::new(""))));
        drop(all);
        assert_eq!(
            Str::default().header().count.load(Ordering::Relaxed),
            STATIC
        );
    }

    #[test]
    fn raw_round_trip() {
        let a = Str::new("raw");
        let b = a.clone();
        // SAFETY: the pointer comes from `into_raw` right here.
        let c = unsafe { Str::from_raw(a.into_raw()) };
        assert!(b.same(&c));
        assert_eq!(b.header().count.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn several_threads_count_marked_blocks() {
        let count = AtomicU32::new(1);
        assert!(left(&count));
        count.store(MARKED | 1, Ordering::Relaxed);
        let last = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..4)
                .map(|_| {
                    keep(&count);
                    scope.spawn(|| {
                        for _ in 0..10_000 {
                            keep(&count);
                            assert!(!left(&count));
                        }
                        left(&count)
                    })
                })
                .collect();
            let ends = threads.into_iter().map(|thread| thread.join().unwrap());
            ends.filter(|was_last| *was_last).count()
        });
        assert_eq!((last, count.load(Ordering::Relaxed)), (0, MARKED | 1));
        assert!(left(&count));
        let forever = AtomicU32::new(STATIC);
        keep(&forever);
        assert!(!left(&forever) && forever.load(Ordering::Relaxed) == STATIC);
    }
}
