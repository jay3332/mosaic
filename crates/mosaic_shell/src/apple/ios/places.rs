//! Places in the text for the text system, in units of UTF-16.

use std::ops::Range as Indices;

use objc2::rc::Retained;
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use objc2_ui_kit::{UITextPosition, UITextRange};

declare_class!(
    /// A place in the text, in units of UTF-16.
    struct Position;

    // SAFETY: nothing is done when it is freed.
    unsafe impl ClassType for Position {
        #[inherits(NSObject)]
        type Super = UITextPosition;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicTextPosition";
    }

    impl DeclaredClass for Position {
        type Ivars = usize;
    }
);

declare_class!(
    /// A part of the text.
    struct Range;

    // SAFETY: as above.
    unsafe impl ClassType for Range {
        #[inherits(NSObject)]
        type Super = UITextRange;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicTextRange";
    }

    impl DeclaredClass for Range {
        type Ivars = (usize, usize);
    }

    // SAFETY: the types are those of the methods that are replaced.
    unsafe impl Range {
        #[method(isEmpty)]
        fn is_empty(&self) -> bool {
            self.ivars().0 == self.ivars().1
        }

        #[method_id(start)]
        fn start(&self) -> Retained<UITextPosition> {
            position(MainThreadMarker::from(self), self.ivars().0)
        }

        #[method_id(end)]
        fn end(&self) -> Retained<UITextPosition> {
            position(MainThreadMarker::from(self), self.ivars().1)
        }
    }
);

pub(super) fn position(mtm: MainThreadMarker, index: usize) -> Retained<UITextPosition> {
    let this = mtm.alloc::<Position>().set_ivars(index);
    // SAFETY: the initializer of `NSObject`.
    let this: Retained<Position> = unsafe { msg_send_id![super(this), init] };
    Retained::into_super(this)
}

pub(super) fn text_range(mtm: MainThreadMarker, range: Indices<usize>) -> Retained<UITextRange> {
    let this = mtm.alloc::<Range>().set_ivars((range.start, range.end));
    // SAFETY: the initializer of `NSObject`.
    let this: Retained<Range> = unsafe { msg_send_id![super(this), init] };
    Retained::into_super(this)
}

/// Reads a position, all of which come from here.
pub(super) fn index(position: &UITextPosition) -> usize {
    if !position.is_kind_of::<Position>() {
        return 0;
    }
    // SAFETY: just checked.
    *unsafe { &*std::ptr::from_ref(position).cast::<Position>() }.ivars()
}
