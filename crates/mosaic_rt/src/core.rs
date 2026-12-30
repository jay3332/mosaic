//! What the core and the generated code provide, and blocks of memory that both sides use.

use std::ffi::{c_char, c_void};
use std::mem::offset_of;
use std::ptr::NonNull;
use std::sync::atomic::AtomicU32;

use mosaic_scene::{Str, StrHeader, StrMemory};

pub(crate) use crate::abi::borrow;
use crate::abi::{
    App, Dict, DictEntry, Frame, Item, List, Map, Op, STATIC, Size, Surroundings, Text, TextRef,
    Type,
};

unsafe extern "C" {
    pub(crate) fn mos_alloc(size: usize) -> *mut c_void;
    pub(crate) fn mos_free(block: *mut c_void, size: usize);
    fn mos_alloc_aside(size: usize) -> *mut c_void;
    pub(crate) fn mos_start(app: *const App);
    #[cfg(any(
        feature = "desktop",
        feature = "headless",
        feature = "terminal",
        feature = "command-line",
        target_family = "wasm"
    ))]
    pub(crate) fn mos_window_open(
        window: u32,
        root: u32,
        around: *const Surroundings,
    ) -> *mut Frame;
    #[cfg(any(
        feature = "desktop",
        feature = "test",
        feature = "embed",
        all(feature = "command-line", feature = "terminal")
    ))]
    pub(crate) fn mos_window_closed(window: *mut Frame);
    pub(crate) fn mos_surroundings_set(window: *mut Frame, around: *const Surroundings);
    pub(crate) fn mos_settle();
    pub(crate) fn mos_handles();
    #[cfg(feature = "test")]
    pub(crate) fn mos_begun() -> *const c_char;
    pub(crate) fn mos_resized(cx: *mut c_void, size: Size);
    pub(crate) fn mos_state_changed(cx: *mut c_void, holds: u32);
    pub(crate) fn mos_mounted() -> bool;
    pub(crate) fn mos_item_around(frame: *mut c_void, item: *mut Item) -> bool;
    pub(crate) fn mos_node_after(frame: *mut c_void, pos: u32) -> u32;
    pub(crate) fn mos_finished(op: *mut Op, result: *mut c_void);
    pub(crate) fn mos_wake_at() -> f64;
    pub(crate) fn mos_wake(now: f64);
    pub(crate) fn mos_end();
    pub(crate) static mut mos_turn: u32;
    pub(crate) fn mos_stack_ends(end: *const c_char);
    pub(crate) fn mos_thread_begins(stack_end: *const c_char);
    fn mos_list_new(room: u32, item_size: u32) -> *mut List<u8>;
    fn mos_map_new(room: u32, of: *const Type) -> Dict;
    fn mos_map_append(map: Dict, hash: u32, entry_size: u32) -> *mut c_void;
    fn mos_str_hash(text: TextRef) -> u32;
}

/// The number of the turn that runs, or that will come next.
pub(crate) fn turn() -> u32 {
    // SAFETY: only the thread of the program uses it.
    unsafe { mos_turn }
}

/// How much the core allocates for a string: `mos_str_size`. There is room for a zero at the end.
pub(crate) const fn text_size(bytes: u32) -> usize {
    let size = size_of::<Text>() + bytes as usize + 1;
    if size <= 64 {
        return size.next_multiple_of(16);
    }
    let step = 1 << ((size - 1).ilog2() - 2);
    size.next_multiple_of(step)
}

/// From now on the scene and the program free each other's text. Must be the first thing that happens.
pub(crate) fn share_text() {
    fn take(bytes: u32) -> NonNull<StrHeader> {
        // SAFETY: the size isn't 0. The core stops the program when there is no memory.
        let block = unsafe { mos_alloc(text_size(bytes)) };
        NonNull::new(block.cast()).expect("mos_alloc never gives null")
    }
    unsafe fn give_back(block: NonNull<StrHeader>, bytes: u32) {
        // SAFETY: the caller promises that the block was made for as many bytes.
        unsafe { mos_free(block.as_ptr().cast(), text_size(bytes)) }
    }
    Str::set_memory(StrMemory { take, give_back });
}

/// A string that the program lends, with an owner more.
///
/// # Safety
/// `text` is a string of the program.
pub(crate) unsafe fn keep(text: TextRef) -> Str {
    // SAFETY: strings of the program are what `Str` expects after `share_text`. The owner of the program is kept, because this one is
    // forgotten after it was copied.
    let lent = std::mem::ManuallyDrop::new(unsafe { Str::from_raw(text.cast()) });
    Str::clone(&lent)
}

/// A string that the program gives away.
///
/// # Safety
/// `text` is a string of the program that the caller owns.
pub(crate) unsafe fn take(text: TextRef) -> Str {
    // SAFETY: see `keep`.
    unsafe { Str::from_raw(text.cast()) }
}

/// Gives a string to the program.
pub(crate) fn give(text: Str) -> TextRef {
    text.into_raw().cast_mut().cast()
}

/// Makes a string for the program.
pub(crate) fn give_new(text: &str) -> TextRef {
    give(Str::new(text))
}

/// Makes a list for the program out of items that it takes over.
pub(crate) fn give_list<T>(items: impl ExactSizeIterator<Item = T>) -> *mut List<T> {
    let room = items.len() as u32;
    // SAFETY: the list has room for all items, and its header says how many there are only after they were written.
    unsafe {
        let list = mos_list_new(room, size_of::<T>() as u32).cast::<List<T>>();
        if room == 0 {
            return list; // which is that of the core for all empty lists
        }
        let at = (&raw mut (*list).at).cast::<T>();
        let mut count = 0;
        for item in items.take(room as usize) {
            at.add(count as usize).write(item);
            count += 1;
        }
        (*list).count = count;
        list
    }
}

/// Frees a list of strings that [`give_list`] has made and the program has only borrowed. It may have kept it.
///
/// # Safety
/// The caller owns the list.
pub(crate) unsafe fn free_texts(list: *mut List<TextRef>) {
    // SAFETY: the last owner frees the strings too, which belong to the list.
    unsafe {
        if left(list) {
            for text in List::items(list) {
                drop(take(*text));
            }
            let size = size_of::<List<TextRef>>() + (*list).room as usize * size_of::<TextRef>();
            mos_free(list.cast(), size);
        }
    }
}

/// Frees a `Bytes` that [`give_bytes`] has made, unless the program has kept it.
///
/// # Safety
/// The caller owns the list.
pub(crate) unsafe fn free_bytes(list: *mut List<u8>) {
    // SAFETY: the size is that which the core uses for lists.
    unsafe {
        if left(list) {
            let size = size_of::<List<u8>>() + (*list).room as usize;
            mos_free(list.cast(), size);
        }
    }
}

/// Makes a `Bytes` for the program.
pub(crate) fn give_bytes(bytes: &[u8]) -> *mut List<u8> {
    assert!(bytes.len() <= MOST, "a list has at most 2^31 items");
    // SAFETY: the list has room for all bytes.
    unsafe {
        let list = mos_list_new(bytes.len() as u32, 1);
        if !bytes.is_empty() {
            let at = (&raw mut (*list).at).cast::<u8>();
            at.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            (*list).count = bytes.len() as u32;
        }
        list
    }
}

/// A large block for the program that another thread fills: a list or a text, whose bytes come after `HEAD` bytes.
#[derive(Debug)]
pub(crate) struct Aside {
    block: NonNull<u8>,
    head: usize,
    size: usize,
}
// SAFETY: nobody else knows the block.
unsafe impl Send for Aside {}

/// Who gets less than this can as well copy it.
const LARGE: usize = 64 << 10;

impl Aside {
    /// For a `Bytes` with this many.
    pub(crate) fn bytes(count: usize) -> Option<Self> {
        Self::new(size_of::<List<u8>>(), count, size_of::<List<u8>>() + count)
    }

    /// For a text of this many bytes.
    pub(crate) fn text(count: usize) -> Option<Self> {
        Self::new(size_of::<Text>(), count, text_size(count.try_into().ok()?))
    }

    fn new(head: usize, count: usize, size: usize) -> Option<Self> {
        if !(LARGE..=MOST).contains(&count) {
            return None;
        }
        // SAFETY: every thread may ask.
        let block = NonNull::new(unsafe { mos_alloc_aside(size) }.cast())?;
        Some(Self { block, head, size })
    }

    /// The place for `count` bytes.
    pub(crate) fn place(&mut self, count: usize) -> &mut [u8] {
        assert!(count <= self.size - self.head, "the block is too small");
        // SAFETY: the block has them, and they are 0 at first.
        unsafe { std::slice::from_raw_parts_mut(self.block.as_ptr().add(self.head), count) }
    }

    fn give<T>(self, header: T) -> *mut T {
        let at = std::mem::ManuallyDrop::new(self).block.as_ptr().cast::<T>();
        // SAFETY: the block begins with it, and belongs to the program from now on.
        unsafe { at.write(header) };
        at
    }

    /// The first `count` bytes as a `Bytes`.
    pub(crate) fn give_bytes(self, count: usize) -> *mut List<u8> {
        let room = self.size - self.head;
        assert!(count <= room, "the block is too small");
        self.give(List {
            owners: 1,
            count: count as u32,
            room: room as u32,
            unused: 0,
            at: [],
        })
    }

    /// The bytes as a text, which has this many characters. They are UTF-8, and exactly as many as were asked for.
    pub(crate) fn give_text(self, bytes: usize, chars: usize) -> TextRef {
        assert_eq!(text_size(bytes as u32), self.size, "another size");
        self.give(Text {
            owners: 1,
            bytes: bytes as u32,
            chars: chars as u32,
        })
    }
}
impl Drop for Aside {
    fn drop(&mut self) {
        // SAFETY: nobody has it, and it is larger than any for which it matters which thread does this.
        unsafe { mos_free(self.block.as_ptr().cast(), self.size) }
    }
}

/// How many bytes a list or a text of the program can have.
pub(crate) const MOST: usize = i32::MAX as usize;

/// Makes a `Map<string, string>` for the program. No key may be there twice.
pub(crate) fn give_dict(entries: &[(String, String)]) -> Dict {
    unsafe extern "C" fn keep_all(entries: *const c_void, count: u32) {
        for i in 0..count as usize {
            // SAFETY: the core calls this with neighbors of this type.
            let entry = unsafe { &*entries.cast::<DictEntry>().add(i) };
            if entry.hash != 0 {
                for text in [entry.key, entry.value] {
                    // SAFETY: entries that aren't gaps have both strings.
                    std::mem::forget(unsafe { keep(text) });
                }
            }
        }
    }
    unsafe extern "C" fn drop_all(entries: *mut c_void, count: u32) {
        for i in 0..count as usize {
            // SAFETY: as above, and the map gives up its owners.
            unsafe {
                let entry = &*entries.cast::<DictEntry>().add(i);
                if entry.hash != 0 {
                    drop(take(entry.key));
                    drop(take(entry.value));
                }
            }
        }
    }
    static ENTRY: Type = Type {
        size: size_of::<DictEntry>() as u32,
        keep: Some(keep_all),
        drop: Some(drop_all),
    };
    // SAFETY: the map has room for all entries, and each is written where the core wants it.
    unsafe {
        let map = mos_map_new(entries.len() as u32, &ENTRY);
        for (key, value) in entries {
            let (key, value) = (give_new(key), give_new(value));
            let hash = mos_str_hash(key);
            let entry = mos_map_append(map, hash, ENTRY.size).cast::<DictEntry>();
            entry.write(DictEntry { hash, key, value });
        }
        map
    }
}

/// The entries of a `Map<string, string>` that the program lends.
///
/// # Safety
/// `map` is such a map.
pub(crate) unsafe fn entries(map: Dict) -> Vec<(String, String)> {
    // SAFETY: `used` entries follow the header. Those with a hash have both strings. The empty map is only a header, for entries of every type,
    // so it can be at a place where such entries can't be.
    unsafe {
        let used = map
            .byte_add(offset_of!(Map<DictEntry>, used))
            .cast::<u32>()
            .read();
        let at = map
            .byte_add(offset_of!(Map<DictEntry>, at))
            .cast::<DictEntry>();
        (0..used as usize)
            .map(|i| &*at.add(i))
            .filter(|entry| entry.hash != 0)
            .map(|entry| (borrow(entry.key).to_owned(), borrow(entry.value).to_owned()))
            .collect()
    }
}

/// Whether a block lives as long as the program.
///
/// # Safety
/// `block` points to a counted block.
pub(crate) unsafe fn is_static<T>(block: *const T) -> bool {
    // SAFETY: counted blocks start with the number of their owners.
    unsafe { block.cast::<u32>().read() == STATIC }
}

/// Takes an owner of a block away. True if it was the last one, and the caller must free the block.
///
/// # Safety
/// `block` points to a counted block, and the caller gives up an owner of it.
pub(crate) unsafe fn left<T>(block: *mut T) -> bool {
    // SAFETY: counted blocks start with the number of their owners, which all threads read and write as atomics.
    mosaic_scene::left(unsafe { AtomicU32::from_ptr(block.cast()) })
}

/// Stand-ins for the unit tests of this crate, which have no program.
#[cfg(test)]
mod stand_ins {
    use std::alloc::{Layout, alloc, dealloc};

    use super::*;

    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 16).unwrap()
    }

    #[unsafe(no_mangle)]
    extern "C" fn mos_alloc(size: usize) -> *mut c_void {
        // SAFETY: nobody asks for nothing.
        unsafe { alloc(layout(size)).cast() }
    }
    #[unsafe(no_mangle)]
    extern "C" fn mos_alloc_aside(size: usize) -> *mut c_void {
        // SAFETY: nobody asks for nothing.
        unsafe { std::alloc::alloc_zeroed(layout(size)).cast() }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn mos_free(block: *mut c_void, size: usize) {
        // SAFETY: blocks are given back with the size that was asked for.
        unsafe { dealloc(block.cast(), layout(size)) }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn mos_list_new(room: u32, item_size: u32) -> *mut List<u8> {
        let list = mos_alloc(16 + (room * item_size) as usize).cast::<List<u8>>();
        // SAFETY: the block has room for the header.
        unsafe {
            (&raw mut (*list).owners).write(1);
            (&raw mut (*list).count).write(0);
            (&raw mut (*list).room).write(room);
        }
        list
    }

    macro_rules! never {
        ($($name:ident($($arg:ty),*) $(-> $out:ty)?;)*) => {
            $(#[unsafe(no_mangle)] extern "C" fn $name($(_: $arg),*) $(-> $out)? {
                unreachable!("there is no program in these tests")
            })*
        };
    }
    never! {
        mos_start(*const App);
        mos_window_open(u32, u32, *const Surroundings) -> *mut Frame;
        mos_window_closed(*mut Frame);
        mos_surroundings_set(*mut Frame, *const Surroundings);
        mos_settle();
        mos_handles();
        mos_begun() -> *const c_char;
        mos_resized(*mut c_void, Size);
        mos_state_changed(*mut c_void, u32);
        mos_mounted() -> bool;
        mos_item_around(*mut c_void, *mut Item) -> bool;
        mos_node_after(*mut c_void, u32) -> u32;
        mos_finished(*mut Op, *mut c_void);
        mos_wake_at() -> f64;
        mos_wake(f64);
        mos_end();
        mos_map_new(u32, *const Type) -> Dict;
        mos_map_append(Dict, u32, u32) -> *mut c_void;
        mos_str_hash(TextRef) -> u32;
        mos_str_utf8(*const c_char, usize) -> TextRef;
    }
    #[unsafe(no_mangle)]
    static mut mos_turn: u32 = 1;
    #[unsafe(no_mangle)]
    extern "C" fn mos_stack_ends(_: *const c_char) {}
    #[unsafe(no_mangle)]
    extern "C" fn mos_thread_begins(_: *const c_char) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_takes_what_the_core_expects() {
        // The same steps as `mos_str_size`, written differently.
        let expected = |bytes: usize| {
            let size = 13 + bytes;
            if size <= 64 {
                return size.div_ceil(16) * 16;
            }
            let mut top = 64;
            while top * 2 < size {
                top *= 2;
            }
            size.div_ceil(top / 4) * (top / 4)
        };
        for bytes in (0..5000).chain([65_522, 65_523, 65_524, 1 << 30]) {
            assert_eq!(text_size(bytes), expected(bytes as usize), "{bytes}");
        }
    }

    #[test]
    fn strings_go_back_and_forth() {
        share_text();
        let ours = give_new("höher");
        // SAFETY: `ours` is a string with one owner.
        unsafe {
            assert_eq!(((*ours).owners, (*ours).bytes, (*ours).chars), (1, 6, 5));
            assert_eq!(borrow(ours), "höher");
            let kept = keep(ours);
            assert_eq!((*ours).owners, 2);
            drop(take(ours));
            assert_eq!(((*ours).owners, &*kept), (1, "höher"));
        }
        assert_eq!(unsafe { borrow(std::ptr::null_mut()) }, "");
    }
}
