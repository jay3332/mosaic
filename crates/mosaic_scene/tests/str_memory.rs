//! Text whose memory belongs to a compiled program. In a test program of its own, because it changes every `Str` of the process.

use std::alloc::{Layout, alloc, dealloc};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use mosaic_scene::{Str, StrHeader, StrMemory};

static TAKEN: AtomicUsize = AtomicUsize::new(0);
static GIVEN_BACK: AtomicUsize = AtomicUsize::new(0);

/// Blocks with more room than the text needs, as programs have them.
fn layout(bytes: u32) -> Layout {
    let size = (size_of::<StrHeader>() + bytes as usize).next_multiple_of(16);
    Layout::from_size_align(size, 8).unwrap()
}

fn take(bytes: u32) -> NonNull<StrHeader> {
    TAKEN.fetch_add(layout(bytes).size(), Relaxed);
    // SAFETY: the size isn't 0.
    NonNull::new(unsafe { alloc(layout(bytes)) }.cast()).unwrap()
}

unsafe fn give_back(block: NonNull<StrHeader>, bytes: u32) {
    GIVEN_BACK.fetch_add(layout(bytes).size(), Relaxed);
    // SAFETY: all blocks here are made for as many bytes as they say.
    unsafe { dealloc(block.as_ptr().cast(), layout(bytes)) }
}

#[test]
fn both_sides_free_each_others_text() {
    let memory = StrMemory { take, give_back };
    assert!(Str::set_memory(memory));
    assert!(!Str::set_memory(memory));

    let ours = Str::new("made by the scene");
    assert_eq!(TAKEN.load(Relaxed), 32);
    let shared = ours.clone();
    drop(ours);
    assert_eq!(GIVEN_BACK.load(Relaxed), 0);
    drop(shared);
    assert_eq!(GIVEN_BACK.load(Relaxed), 32);

    // What a program does to make text: owners, bytes, characters, and the text.
    let text = "von außen";
    let block = take(text.len() as u32);
    // SAFETY: the block has room for three numbers and the text.
    let theirs = unsafe {
        let numbers = block.as_ptr().cast::<u32>();
        [1, text.len() as u32, 9]
            .iter()
            .enumerate()
            .for_each(|(i, n)| numbers.add(i).write(*n));
        numbers
            .add(3)
            .cast::<u8>()
            .copy_from_nonoverlapping(text.as_ptr(), text.len());
        Str::from_raw(block.as_ptr())
    };
    assert_eq!((&*theirs, theirs.char_count()), (text, 9));
    drop(theirs);
    assert_eq!(TAKEN.load(Relaxed), GIVEN_BACK.load(Relaxed));

    // The empty text is not a block.
    let before = TAKEN.load(Relaxed);
    drop(Str::new(""));
    assert_eq!(TAKEN.load(Relaxed), before);
}
