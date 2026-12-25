//! Calls with every picture of a display.

use std::cell::Cell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, mpsc};

use block2::{Block, RcBlock};
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability, sel};
use objc2_foundation::{NSObject, NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::CADisplayLink;

use super::super::run_loop::{Ref, SourceContext, Wake};

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C-unwind" {
    static kCFRunLoopCommonModes: Ref;
    static kCFRunLoopDefaultMode: Ref;
    fn CFRunLoopGetCurrent() -> Ref;
    fn CFRunLoopRunInMode(mode: Ref, seconds: f64, once: u8) -> i32;
    fn CFRunLoopWakeUp(run_loop: Ref);
    fn CFRunLoopPerformBlock(run_loop: Ref, mode: Ref, block: &Block<dyn Fn()>);
    fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
    fn CFRunLoopSourceCreate(allocator: Ref, order: isize, context: *mut SourceContext) -> Ref;
}

unsafe extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}

/// When the picture will be seen that the display has asked for last, if nobody has painted it yet.
struct Tick {
    /// In milliseconds, as bits.
    time: AtomicU64,
    wake: Arc<Wake>,
}

/// Not a time of any picture.
const NONE: u64 = u64::MAX;

impl Tick {
    fn new(wake: Arc<Wake>) -> Self {
        Self {
            time: AtomicU64::new(NONE),
            wake,
        }
    }

    fn set(&self, time: f64) {
        self.time.store(time.to_bits(), Ordering::Release);
        self.wake.post();
    }

    /// If the program was busy for longer, only the last one counts.
    fn take(&self) -> Option<f64> {
        let time = self.time.swap(NONE, Ordering::AcqRel);
        (time != NONE).then(|| f64::from_bits(time))
    }
}

declare_class!(
    struct Target;

    // SAFETY: what it has can be used on all threads, and nothing is done when it is freed.
    unsafe impl ClassType for Target {
        type Super = NSObject;
        type Mutability = mutability::Immutable;
        const NAME: &'static str = "MosaicLinkTarget";
    }

    impl DeclaredClass for Target {
        type Ivars = Arc<Tick>;
    }

    // SAFETY: the type is the one that links call.
    unsafe impl Target {
        #[method(mosaicFrame:)]
        fn frame_due(&self, link: &CADisplayLink) {
            // SAFETY: a plain query.
            self.ivars().set(unsafe { link.targetTimestamp() } * 1000.0);
        }
    }
);

/// A link on a thread that only passes its calls on.
///
/// On the main thread, macOS calls all links as often as the main display shows pictures. A window on another display with
/// 144 a second gets 120 then, and unevenly. On any other thread it gets all of them.
pub(crate) struct Link {
    link: Retained<CADisplayLink>,
    tick: Arc<Tick>,
}

/// Something that is used on the thread of the links only, once it is there.
struct Sent<T>(T);

// SAFETY: links may be passed to another thread, and are used by one at a time.
unsafe impl<T> Send for Sent<T> {}

/// The run loop of that thread.
struct Home(Ref);

// SAFETY: a run loop may be used from all threads.
unsafe impl Send for Home {}
// SAFETY: as above.
unsafe impl Sync for Home {}

impl Link {
    /// `make` gets what the link has to call, and how. It is paused.
    pub(crate) fn new(
        wake: Arc<Wake>,
        make: impl FnOnce(&NSObject, objc2::runtime::Sel) -> Option<Retained<CADisplayLink>>,
    ) -> Option<Self> {
        let tick = Arc::new(Tick::new(wake));
        let target: Allocated<Target> = Target::alloc();
        let target = target.set_ivars(tick.clone());
        // SAFETY: the initializer of `NSObject`.
        let target: Retained<Target> = unsafe { msg_send_id![super(target), init] };
        let link = make(&target, sel!(mosaicFrame:))?;
        let this = Self { link, tick };
        this.with(|link| {
            // SAFETY: a valid link, and the run loop of this thread.
            unsafe {
                link.setPaused(true);
                link.addToRunLoop_forMode(&NSRunLoop::currentRunLoop(), NSRunLoopCommonModes);
            }
        });
        Some(this)
    }

    /// Does something with it on its thread, soon, and in the order of these calls.
    pub(crate) fn with(&self, act: impl FnOnce(&CADisplayLink) + 'static) {
        let link = Sent(self.link.clone());
        perform(move || {
            let link = link;
            act(&link.0);
        });
    }

    pub(crate) fn pause(&self, on: bool) {
        // SAFETY: a valid link.
        self.with(move |link| unsafe { link.setPaused(on) });
    }

    /// When the picture will be seen that the display has asked for, once for each.
    pub(crate) fn take(&self) -> Option<f64> {
        self.tick.take()
    }

    pub(crate) fn end(self) {
        // SAFETY: a valid link. It lets go of its target.
        self.with(|link| unsafe { link.invalidate() });
    }
}

/// Calls a function on the thread of the links, which starts with the first.
fn perform(act: impl FnOnce() + 'static) {
    static THREAD: OnceLock<Option<Home>> = OnceLock::new();
    let thread = THREAD.get_or_init(|| {
        let (send, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("frames".into())
            .stack_size(128 << 10)
            .spawn(move || run(&send))
            .ok()?;
        receive.recv().ok()
    });
    let Some(Home(run_loop)) = thread else { return };
    let act = Cell::new(Some(act));
    let block = RcBlock::new(move || {
        if let Some(act) = act.take() {
            autoreleasepool(|_| act());
        }
    });
    // SAFETY: the run loop lives as long as the process, and copies the block. What the block has is sent to that thread and only used there.
    unsafe {
        CFRunLoopPerformBlock(*run_loop, kCFRunLoopCommonModes, &block);
        CFRunLoopWakeUp(*run_loop);
    }
}

fn run(started: &mpsc::Sender<Home>) {
    extern "C-unwind" fn nothing(_: Ref) {}
    const USER_INTERACTIVE: u32 = 0x21;
    const LONG: f64 = 1e10;
    let mut context = SourceContext::new(nothing);
    // SAFETY: the types are those of the headers. A run loop without a source would end at once, so it gets one that nobody uses.
    unsafe {
        pthread_set_qos_class_self_np(USER_INTERACTIVE, 0);
        let source = CFRunLoopSourceCreate(null_mut(), 0, &raw mut context);
        CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopCommonModes);
        let _ = started.send(Home(CFRunLoopGetCurrent()));
        loop {
            // Returns after each call of a link, so that nothing piles up in the pool.
            autoreleasepool(|_| CFRunLoopRunInMode(kCFRunLoopDefaultMode, LONG, 1));
        }
    }
}
