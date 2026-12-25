//! Memory that the program draws into and the compositor shows without a copy.
//!
//! A layer only notices a new picture when it is another object, and the compositor may be reading the last one. So there are two or three, and each
//! remembers which frame it holds. When nothing moves any more, the system may take back the memory of those that aren't shown.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{CGFloat, CGPoint, CGRect, NSDictionary, NSNumber, NSString, ns_string};
use objc2_quartz_core::{CALayer, CATransaction, kCAGravityTopLeft};

use crate::app::{PixelFormat, Target};
use crate::geometry::{Damage, Metrics};

/// How many frames back the content of a picture is still useful.
const HISTORY: usize = 4;
/// More would only show later what is drawn now.
const MAX: usize = 3;

type Ref = *mut c_void;

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    static kIOSurfaceWidth: &'static NSString;
    static kIOSurfaceHeight: &'static NSString;
    static kIOSurfaceBytesPerElement: &'static NSString;
    static kIOSurfacePixelFormat: &'static NSString;
    fn IOSurfaceCreate(properties: &NSDictionary<NSString, NSNumber>) -> Ref;
    fn IOSurfaceLock(surface: Ref, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: Ref, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(surface: Ref) -> *mut c_void;
    fn IOSurfaceGetBytesPerRow(surface: Ref) -> usize;
    fn IOSurfaceIsInUse(surface: Ref) -> u8;
    fn IOSurfaceSetValue(surface: Ref, key: &NSString, value: Ref);
    fn IOSurfaceSetPurgeable(surface: Ref, state: u32, old: *mut u32) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: Ref);
}

const READ_ONLY: u32 = 1;

/// The memory has to stay.
const KEPT: u32 = 0;
/// The system may take the memory when it needs some. It doesn't count as that of the program.
const VOLATILE: u32 = 1;
/// It has done so.
const EMPTY: u32 = 2;

/// One picture.
struct Picture {
    surface: Ref,
    width: u32,
    height: u32,
    /// In pixels.
    stride: u32,
    /// The frame it holds, 0 when its content is undefined.
    frame: u64,
    /// Whether the system may take its memory.
    rests: bool,
}

impl Picture {
    /// Lets the system take its memory, or keeps that from now on.
    fn rest(&mut self, on: bool) {
        if self.rests == on {
            return;
        }
        let (state, mut old) = (if on { VOLATILE } else { KEPT }, KEPT);
        // SAFETY: a valid surface.
        let result = unsafe { IOSurfaceSetPurgeable(self.surface, state, &raw mut old) };
        self.rests = on && result == 0;
        if old == EMPTY {
            self.frame = 0;
        }
    }

    fn is_in_use(&self) -> bool {
        // SAFETY: a valid surface.
        unsafe { IOSurfaceIsInUse(self.surface) != 0 }
    }

    fn new(width: u32, height: u32) -> Option<Rc<std::cell::RefCell<Self>>> {
        let number = NSNumber::new_u32;
        // SAFETY: constants of the system. The keys and the values are what the function expects.
        let surface = unsafe {
            let keys = [
                kIOSurfaceWidth,
                kIOSurfaceHeight,
                kIOSurfaceBytesPerElement,
                kIOSurfacePixelFormat,
            ];
            let values = vec![
                number(width),
                number(height),
                number(4),
                number(u32::from_be_bytes(*b"BGRA")),
            ];
            IOSurfaceCreate(&NSDictionary::from_vec(&keys, values))
        };
        if surface.is_null() {
            return None;
        }
        // Without this, displays with more colors would show everything too colorful.
        // SAFETY: the surface is valid, and this is what the key is for.
        let stride = unsafe {
            IOSurfaceSetValue(
                surface,
                ns_string!("IOSurfaceColorSpace"),
                kCGColorSpaceSRGB,
            );
            IOSurfaceGetBytesPerRow(surface) / 4
        };
        Some(Rc::new(std::cell::RefCell::new(Self {
            surface,
            width,
            height,
            stride: stride as u32,
            frame: 0,
            rests: false,
        })))
    }

    fn len(&self) -> usize {
        self.stride as usize * self.height as usize
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: made in `new`. The layer has its own reference.
        unsafe { CFRelease(self.surface) };
    }
}

type Shared = Rc<std::cell::RefCell<Picture>>;

/// Lets the processor use a picture for a while.
struct Lock(Shared, u32);

impl Lock {
    fn new(picture: &Shared, options: u32) -> Option<Self> {
        // SAFETY: a valid surface.
        let result = unsafe { IOSurfaceLock(picture.borrow().surface, options, null_mut()) };
        (result == 0).then(|| Self(picture.clone(), options))
    }

    fn start(&self) -> *mut u32 {
        // SAFETY: a valid surface that is locked.
        unsafe { IOSurfaceGetBaseAddress(self.0.borrow().surface).cast() }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: locked with the same options.
        unsafe { IOSurfaceUnlock(self.0.borrow().surface, self.1, null_mut()) };
    }
}

/// The pictures of a window, and the layer that shows them.
pub(super) struct Screen {
    layer: Retained<CALayer>,
    pictures: Vec<Shared>,
    frame: u64,
    /// What changed in frame `n`, at `n % HISTORY`.
    history: [Damage; HISTORY],
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}

impl Screen {
    /// Adds a layer to the one of a view. Not that one itself, because the view changes it as it likes.
    pub(super) fn new(parent: &CALayer, opaque: bool) -> Self {
        let layer = CALayer::new();
        parent.addSublayer(&layer);
        layer.setAnchorPoint(CGPoint::new(0.0, 0.0));
        layer.setGeometryFlipped(true);
        // SAFETY: a constant of the system.
        layer.setContentsGravity(unsafe { kCAGravityTopLeft });
        layer.setOpaque(opaque);
        Self {
            layer,
            pictures: Vec::new(),
            frame: 0,
            history: [Damage::ALL; HISTORY],
        }
    }

    /// Finds a picture that isn't shown, or makes one.
    fn acquire(&mut self, width: u32, height: u32) -> Option<Shared> {
        self.pictures.retain(|p| {
            let p = p.borrow();
            (p.width, p.height) == (width, height)
        });
        // The compositor takes a new one a little after it was given to the layer, so the last one counts as used in any case.
        let free = |p: &&Shared| {
            let p = p.borrow();
            p.frame == 0 || p.frame != self.frame && !p.is_in_use()
        };
        let newest = self
            .pictures
            .iter()
            .filter(free)
            .max_by_key(|p| p.borrow().frame)
            .cloned();
        if newest.is_some() {
            return newest;
        }
        if self.pictures.len() < MAX {
            let new = Picture::new(width, height)?;
            self.pictures.push(new.clone());
            return Some(new);
        }
        // It holds on to all of them. The oldest is the least likely to be seen still.
        self.pictures
            .iter()
            .min_by_key(|p| p.borrow().frame)
            .cloned()
    }

    /// How many frames ago a picture was shown, and what has changed since then.
    fn age(&self, frame: u64) -> (u32, Damage) {
        let passed = self.frame - frame;
        if frame == 0 || passed >= HISTORY as u64 {
            return (0, Damage::ALL);
        }
        let mut stale = Damage::NONE;
        for f in frame + 1..=self.frame {
            stale.add_all(&self.history[f as usize % HISTORY]);
        }
        (passed as u32 + 1, stale)
    }

    /// Prepares a frame, or returns none when there is no memory.
    pub(super) fn begin(&mut self, width: u32, height: u32) -> Option<Drawing> {
        let picture = self.acquire(width, height)?;
        picture.borrow_mut().rest(false);
        let last = self
            .pictures
            .iter()
            .find(|p| p.borrow().frame == self.frame && self.frame > 0);
        let last = last
            .filter(|l| !Rc::ptr_eq(l, &picture))
            .and_then(|l| Lock::new(l, READ_ONLY));
        let (age, stale) = self.age(picture.borrow().frame);
        Some(Drawing {
            lock: Lock::new(&picture, 0)?,
            last,
            age,
            stale,
        })
    }

    /// Shows what was drawn, at once with everything else that changes in this turn of the run loop.
    pub(super) fn end(&mut self, drawing: Drawing, metrics: &Metrics, damage: Damage) {
        let picture = drawing.lock.0.clone();
        // Unlocks them.
        drop(drawing);
        // Not after the size has changed, because the old ones are gone then.
        let shown = self.frame > 0 && self.pictures.iter().any(|p| p.borrow().frame == self.frame);
        if shown && damage.is_none() {
            // This one has caught up, or is as old as before.
            return;
        }
        let damage = if shown { damage } else { Damage::ALL };
        self.frame += 1;
        self.history[self.frame as usize % HISTORY] = damage;
        picture.borrow_mut().frame = self.frame;
        self.place(metrics, || {
            let surface = picture.borrow().surface.cast::<AnyObject>();
            // SAFETY: layers accept surfaces, which are objects.
            unsafe { self.layer.setContents(Some(&*surface)) };
        });
    }

    /// Nothing moves any more: the system may have the memory of all pictures but the one that is shown. False if the compositor still uses another
    /// one.
    pub(super) fn rest(&self) -> bool {
        let mut done = true;
        for picture in &self.pictures {
            let mut picture = picture.borrow_mut();
            if picture.frame == self.frame {
                continue;
            }
            if picture.is_in_use() {
                done = false;
            } else {
                picture.rest(true);
            }
        }
        done
    }

    /// Makes the layer as large as the window, and changes it further, without animation.
    fn place(&self, metrics: &Metrics, change: impl FnOnce()) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let (width, height) = (
            metrics.size.width as CGFloat,
            metrics.size.height as CGFloat,
        );
        self.layer.setFrame(CGRect::new(
            CGPoint::new(0.0, 0.0),
            objc2_foundation::CGSize::new(width, height),
        ));
        self.layer.setContentsScale(metrics.scale as CGFloat);
        change();
        CATransaction::commit();
    }
}

/// A frame that is being drawn.
pub(super) struct Drawing {
    lock: Lock,
    last: Option<Lock>,
    age: u32,
    stale: Damage,
}

impl Drawing {
    /// Where to draw.
    pub(super) fn target(&mut self, scale: f32, time: f64) -> Target<'_> {
        let (picture, len) = (self.lock.0.borrow(), self.lock.0.borrow().len());
        // SAFETY: both are locked and as large as this, and they are different memory. Nobody else writes to the first one while it is locked: the
        // compositor only reads, and frames aren't nested.
        let (pixels, previous) = unsafe {
            let previous = self
                .last
                .as_ref()
                .filter(|l| l.0.borrow().stride == picture.stride);
            (
                std::slice::from_raw_parts_mut(self.lock.start(), len),
                previous.map(|l| std::slice::from_raw_parts(l.start().cast_const(), len)),
            )
        };
        Target {
            pixels,
            width: picture.width,
            height: picture.height,
            stride: picture.stride,
            format: PixelFormat::Bgra,
            scale,
            age: self.age,
            stale: self.stale,
            time,
            previous,
        }
    }
}
