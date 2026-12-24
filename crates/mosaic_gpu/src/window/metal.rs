//! macOS and iOS: a layer of Metal in the view of each window.
//!
//! Its pictures take turns, and what they had before isn't promised. So frames are painted on a texture that stays and is
//! copied, as in all windows that forget.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use mosaic_paint::IRect;
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{msg_send, msg_send_id};
use objc2_foundation::{CGPoint, CGRect, CGSize, NSString};
use objc2_metal::{MTLDevice, MTLPixelFormat};
use objc2_quartz_core::{CALayer, CAMetalDrawable, CAMetalLayer, CATransaction, kCAGravityTopLeft};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::metal::Metal;

#[repr(C)]
struct ColorSpace {
    _private: [u8; 0],
}

// SAFETY: this is what the system calls it.
unsafe impl RefEncode for ColorSpace {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColorSpace", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: &'static NSString;
    fn CGColorSpaceCreateWithName(name: &NSString) -> *mut ColorSpace;
    fn CGColorSpaceRelease(space: *mut ColorSpace);
}

/// Where the device finds the window that is painted.
#[derive(Default)]
pub(crate) struct Screen {
    layer: RefCell<Option<Retained<CAMetalLayer>>>,
    /// Whether its size changes with this frame.
    resizing: Cell<bool>,
    /// Whether there was no picture for this frame, because all of them are still in use.
    missed: Cell<bool>,
}

impl Screen {
    /// The next picture to paint on. Waits if the last ones haven't been seen yet, but not for long.
    pub fn next(&self) -> Option<Retained<ProtocolObject<dyn CAMetalDrawable>>> {
        if self.missed.get() {
            // Once is long enough.
            return None;
        }
        let layer = self.layer.borrow();
        // SAFETY: a valid layer.
        let next = autoreleasepool(|_| unsafe { layer.as_ref()?.nextDrawable() });
        self.missed.set(next.is_none());
        next
    }

    /// Whether the picture has to appear together with other changes of the window.
    pub fn is_resizing(&self) -> bool {
        self.resizing.get()
    }
}

/// The graphics processor.
pub(crate) struct Context {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    screen: Rc<Screen>,
}

/// A window.
pub(crate) struct Surface {
    /// An `NSView` or `UIView`, which may only be used as long as the window exists.
    view: NonNull<AnyObject>,
    layer: Retained<CAMetalLayer>,
    /// In pixels.
    size: (u32, u32),
    /// Pixels per point.
    scale: f64,
    screen: Rc<Screen>,
    /// Whether that is new since the last frame.
    resized: Cell<bool>,
}

/// The graphics processor to use: the one that takes less power if there are two.
fn device() -> Option<Retained<ProtocolObject<dyn MTLDevice>>> {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: the array is ours, as the name of the function says.
        let all = unsafe { Retained::from_raw(objc2_metal::MTLCopyAllDevices().as_ptr()) }?;
        let small = all.iter().find(|d| d.isLowPower() && !d.isHeadless());
        if let Some(small) = small {
            // SAFETY: a valid object.
            return unsafe { Retained::retain(std::ptr::from_ref(small).cast_mut()) };
        }
    }
    // SAFETY: the object is ours, as the name of the function says, or null.
    unsafe { Retained::from_raw(objc2_metal::MTLCreateSystemDefaultDevice()) }
}

/// Whether there is a graphics processor. Some virtual machines have none.
pub(crate) fn exists() -> bool {
    device().is_some()
}

impl Context {
    pub unsafe fn new(_: RawDisplayHandle, _: Option<RawWindowHandle>) -> Result<Self, String> {
        Ok(Self {
            device: device().ok_or("there is no graphics processor")?,
            screen: Rc::default(),
        })
    }

    /// What paints with it.
    pub fn metal(&self) -> Result<Metal, String> {
        Metal::new(self.device.clone(), self.screen.clone())
    }

    pub fn is_for(&self, display: &RawDisplayHandle) -> bool {
        matches!(
            display,
            RawDisplayHandle::AppKit(_) | RawDisplayHandle::UiKit(_)
        )
    }

    pub unsafe fn surface(
        &self,
        window: RawWindowHandle,
        size: (u32, u32),
    ) -> Result<Surface, String> {
        let view: NonNull<c_void> = match window {
            RawWindowHandle::AppKit(w) => w.ns_view,
            RawWindowHandle::UiKit(w) => w.ui_view,
            _ => return Err("Metal can't paint in this window".into()),
        };
        let view = view.cast::<AnyObject>();
        // SAFETY: the caller promises that the view exists. All methods have these types.
        let layer = unsafe {
            let v = view.as_ref();
            if cfg!(target_os = "macos") {
                let () = msg_send![v, setWantsLayer: true];
            }
            let parent: Option<Retained<CALayer>> = msg_send_id![v, layer];
            let parent = parent.ok_or("the window has no layer")?;
            let opaque: bool = if cfg!(target_os = "macos") {
                let window: Option<Retained<AnyObject>> = msg_send_id![v, window];
                window.is_none_or(|w| msg_send![&w, isOpaque])
            } else {
                msg_send![v, isOpaque]
            };
            let layer = CAMetalLayer::new();
            layer.setDevice(Some(&self.device));
            layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            // Pictures are copied there.
            layer.setFramebufferOnly(false);
            layer.setOpaque(opaque);
            layer.setAnchorPoint(CGPoint::new(0.0, 0.0));
            layer.setGeometryFlipped(true);
            layer.setContentsGravity(kCAGravityTopLeft);
            // Without this, displays with more colors would show everything too colorful.
            let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            let () = msg_send![&layer, setColorspace: space];
            CGColorSpaceRelease(space);
            parent.addSublayer(&layer);
            layer
        };
        let mut surface = Surface {
            view,
            layer,
            size: (0, 0),
            scale: 1.0,
            screen: self.screen.clone(),
            resized: Cell::new(true),
        };
        surface.resize(size.0, size.1);
        Ok(surface)
    }

    pub fn enter(&self, surface: Option<&Surface>) -> bool {
        self.screen
            .layer
            .replace(surface.map(|surface| surface.layer.clone()));
        self.screen
            .resizing
            .set(surface.is_some_and(|surface| surface.resized.get()));
        self.screen.missed.set(false);
        true
    }
}

impl Surface {
    /// Pixels per point of the display that the window is on now.
    fn scale(&self) -> f64 {
        // SAFETY: whoever made this promised that the view exists. All methods have these types.
        unsafe {
            let view = self.view.as_ref();
            if cfg!(target_os = "macos") {
                let window: Option<Retained<AnyObject>> = msg_send_id![view, window];
                window.map_or(1.0, |w| msg_send![&w, backingScaleFactor])
            } else {
                msg_send![view, contentScaleFactor]
            }
        }
    }

    /// Whether the window needs [`resize`](Self::resize) although it has as many pixels as before.
    pub fn is_rescaled(&self) -> bool {
        self.scale() != self.scale
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let scale = self.scale();
        self.size = (width, height);
        self.scale = scale;
        self.resized.set(true);
        let points = CGSize::new(f64::from(width) / scale, f64::from(height) / scale);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer
            .setFrame(CGRect::new(CGPoint::new(0.0, 0.0), points));
        self.layer.setContentsScale(scale);
        // SAFETY: a valid layer.
        unsafe {
            self.layer
                .setDrawableSize(CGSize::new(width.into(), height.into()));
            self.layer.setPresentsWithTransaction(true);
        }
        CATransaction::commit();
    }

    pub fn size(&self, _: (u32, u32)) -> (u32, u32) {
        self.size
    }

    pub fn has_ages(&self) -> bool {
        false
    }

    pub fn age(&self) -> u32 {
        0
    }

    pub fn limit(&self, _: &[IRect], _: u32) {}

    /// Whether the last frame wasn't shown.
    pub fn has_missed(&self) -> bool {
        self.screen.missed.get()
    }

    /// The device has shown it, if there was a picture.
    pub fn show(&self, _: &[IRect], _: u32) -> bool {
        if !self.has_missed() && self.resized.replace(false) {
            // SAFETY: a valid layer.
            unsafe { self.layer.setPresentsWithTransaction(false) };
        }
        true
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}
