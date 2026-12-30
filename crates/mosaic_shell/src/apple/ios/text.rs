//! What the keyboard writes into: a view of one point that has the focus while a text field of the program has it.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send, msg_send_id, mutability};
use objc2_foundation::{
    CGPoint, CGRect, CGSize, MainThreadMarker, NSArray, NSAttributedStringKey, NSComparisonResult,
    NSDictionary, NSObject, NSRange, NSSet, NSString,
};
use objc2_ui_kit::{
    NSWritingDirection, UIKeyInput, UIKeyboardType, UIPress, UIPressesEvent, UIResponder,
    UIReturnKeyType, UITextAutocapitalizationType, UITextAutocorrectionType, UITextContentType,
    UITextContentTypeAddressCity, UITextContentTypeAddressState, UITextContentTypeCountryName,
    UITextContentTypeCreditCardNumber, UITextContentTypeEmailAddress, UITextContentTypeFamilyName,
    UITextContentTypeGivenName, UITextContentTypeName, UITextContentTypeOneTimeCode,
    UITextContentTypeOrganizationName, UITextContentTypePassword, UITextContentTypePostalCode,
    UITextContentTypeStreetAddressLine1, UITextContentTypeTelephoneNumber, UITextContentTypeURL,
    UITextContentTypeUsername, UITextInput, UITextInputDelegate, UITextInputStringTokenizer,
    UITextInputTokenizer, UITextInputTraits, UITextLayoutDirection, UITextPosition, UITextRange,
    UITextSelectionRect, UITextStorageDirection, UIView,
};

use super::super::{keys, now, some_range};
#[cfg(not(feature = "accessibility"))]
use super::places::{index, position, text_range};
use super::view::Owner;
use super::window::Window;
use crate::event::{Event, Ime, Key};
use crate::field::Field;
use crate::key::{Modifiers, NamedKey, Physical};
use crate::options::{Purpose, TextInput};

/// The places of the library for assistive technology. While it asks this view about the text, it understands no others.
#[cfg(feature = "accessibility")]
mod known_places {
    use accesskit_ios::{TextPosition, TextRange};
    use objc2::rc::Retained;
    use objc2_foundation::MainThreadMarker;
    use objc2_ui_kit::{UITextPosition, UITextRange};

    pub(super) fn position(mtm: MainThreadMarker, index: usize) -> Retained<UITextPosition> {
        Retained::into_super(TextPosition::new(mtm, index))
    }

    pub(super) fn text_range(
        mtm: MainThreadMarker,
        range: std::ops::Range<usize>,
    ) -> Retained<UITextRange> {
        Retained::into_super(TextRange::new(mtm, range))
    }

    /// Reads a position, all of which come from here.
    pub(super) fn index(position: &UITextPosition) -> usize {
        TextPosition::index(position).unwrap_or(0)
    }
}
#[cfg(feature = "accessibility")]
use known_places::{index, position, text_range};

fn indices(range: &UITextRange) -> std::ops::Range<usize> {
    // SAFETY: plain queries.
    let (start, end) = unsafe { (index(&range.start()), index(&range.end())) };
    start..end.max(start)
}

#[derive(Default)]
pub(super) struct TextState {
    pub(super) window: Owner,
    field: RefCell<Option<Field>>,
    /// The part of the system that wants to hear of changes that it didn't make.
    delegate: RefCell<Option<Retained<ProtocolObject<dyn UITextInputDelegate>>>>,
    tokenizer: OnceCell<Retained<UITextInputStringTokenizer>>,
    /// The keyboard is changing the text.
    typing: Cell<bool>,
    /// The user has put the keyboard away. It comes back when the program is touched again.
    dismissed: Cell<bool>,
    /// The focus is being taken away on purpose.
    leaving: Cell<bool>,
}

declare_class!(
    pub(super) struct TextView;

    // SAFETY: views are used on the main thread, and nothing is done when they are freed.
    unsafe impl ClassType for TextView {
        #[inherits(UIResponder, NSObject)]
        type Super = UIView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicTextView";
    }

    impl DeclaredClass for TextView {
        type Ivars = TextState;
    }

    unsafe impl NSObjectProtocol for TextView {}

    // SAFETY: the types are those of the methods that are replaced.
    unsafe impl TextView {
        #[method(canBecomeFirstResponder)]
        fn can_become_first_responder(&self) -> bool {
            true
        }

        #[method(resignFirstResponder)]
        fn resign_first_responder(&self) -> bool {
            if !self.ivars().leaving.get() {
                self.ivars().dismissed.set(true);
            }
            // SAFETY: the method that is replaced.
            let is_done = unsafe { msg_send![super(self), resignFirstResponder] };
            self.tell_who_types();
            is_done
        }

        #[method(becomeFirstResponder)]
        fn become_first_responder(&self) -> bool {
            // SAFETY: the method that is replaced.
            let is_done = unsafe { msg_send![super(self), becomeFirstResponder] };
            self.tell_who_types();
            is_done
        }

        // For assistive technology this view stands for the field of the program. It hears dots in place of a password.
        #[method_id(accessibilityValue)]
        fn accessibility_value(&self) -> Option<Retained<NSString>> {
            let is_secret = self.purpose() == Purpose::Password;
            self.read(|f| match is_secret {
                true => NSString::from_str(&"\u{2022}".repeat(f.len())),
                false => NSString::from_str(&f.input().text),
            })
        }

        #[cfg(feature = "accessibility")]
        #[method(accessibilityElementDidBecomeFocused)]
        fn became_focused(&self) {
            // SAFETY: the method that is replaced, and a plain query.
            let is_focused: bool = unsafe {
                let () = msg_send![super(self), accessibilityElementDidBecomeFocused];
                msg_send![self, accessibilityElementIsFocused]
            };
            if let Some(window) = self.window().filter(|_| is_focused) {
                window.redirect_accessibility();
            }
        }

        // Keys that type go to the text system, which gets them by passing them on. The window has seen them then.
        #[method(pressesBegan:withEvent:)]
        fn presses_began(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            self.on_presses(presses, true, || {
                // SAFETY: the method that is replaced.
                unsafe { msg_send![super(self), pressesBegan: presses, withEvent: event] }
            });
        }

        #[method(pressesEnded:withEvent:)]
        fn presses_ended(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            self.on_presses(presses, false, || {
                // SAFETY: the method that is replaced.
                unsafe { msg_send![super(self), pressesEnded: presses, withEvent: event] }
            });
        }

        #[method(pressesCancelled:withEvent:)]
        fn presses_cancelled(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            self.on_presses(presses, false, || {
                // SAFETY: the method that is replaced.
                unsafe { msg_send![super(self), pressesCancelled: presses, withEvent: event] }
            });
        }
    }

    // SAFETY: the types are those of the protocol.
    unsafe impl UITextInputTraits for TextView {
        #[method(keyboardType)]
        fn keyboard_type(&self) -> UIKeyboardType {
            match self.purpose() {
                Purpose::Email => UIKeyboardType::EmailAddress,
                Purpose::Url => UIKeyboardType::URL,
                Purpose::Phone => UIKeyboardType::PhonePad,
                Purpose::Number | Purpose::OneTimeCode | Purpose::CardNumber | Purpose::CardCode => UIKeyboardType::NumberPad,
                Purpose::Decimal => UIKeyboardType::DecimalPad,
                Purpose::Search => UIKeyboardType::WebSearch,
                Purpose::CardExpiry => UIKeyboardType::NumbersAndPunctuation,
                _ => UIKeyboardType::Default,
            }
        }

        #[method(autocapitalizationType)]
        fn autocapitalization_type(&self) -> UITextAutocapitalizationType {
            match self.purpose() {
                Purpose::Text => UITextAutocapitalizationType::Sentences,
                Purpose::Name | Purpose::GivenName | Purpose::FamilyName | Purpose::CardName | Purpose::Organization | Purpose::Street | Purpose::City | Purpose::Region | Purpose::Country => UITextAutocapitalizationType::Words,
                Purpose::PostalCode => UITextAutocapitalizationType::AllCharacters,
                _ => UITextAutocapitalizationType::None,
            }
        }

        #[method(autocorrectionType)]
        fn autocorrection_type(&self) -> UITextAutocorrectionType {
            match self.purpose() {
                Purpose::Text | Purpose::Search => UITextAutocorrectionType::Default,
                _ => UITextAutocorrectionType::No,
            }
        }

        #[method(isSecureTextEntry)]
        fn is_secure_text_entry(&self) -> bool {
            self.purpose() == Purpose::Password
        }

        #[method(returnKeyType)]
        fn return_key_type(&self) -> UIReturnKeyType {
            if self.purpose() == Purpose::Search {
                UIReturnKeyType::UIReturnKeySearch
            } else if self.enter_submits() {
                UIReturnKeyType::UIReturnKeySend
            } else {
                UIReturnKeyType::UIReturnKeyDefault
            }
        }

        #[method_id(textContentType)]
        fn text_content_type(&self) -> Option<Retained<UITextContentType>> {
            content_type(self.purpose())
        }
    }

    // SAFETY: the types are those of the protocol.
    unsafe impl UIKeyInput for TextView {
        #[method(hasText)]
        fn has_text(&self) -> bool {
            self.read(|f| f.len() > 0).unwrap_or(false)
        }

        #[method(insertText:)]
        fn insert_text(&self, text: &NSString) {
            // On-screen keyboards have these keys too, and what they do is up to the program.
            match text.to_string().as_str() {
                "\n" | "\r" => self.tap(NamedKey::Enter, Physical::Enter),
                "\t" => self.tap(NamedKey::Tab, Physical::Tab),
                text => self.edit(|f| f.insert(text, None)),
            }
        }

        #[method(deleteBackward)]
        fn delete_backward(&self) {
            if self.read(Field::is_composing).unwrap_or(false) {
                self.edit(|f| f.delete_around(1, 0));
            } else {
                // The program knows best where a character begins.
                self.tap(NamedKey::Backspace, Physical::Backspace);
            }
        }
    }

    // SAFETY: the types are those of the protocol.
    unsafe impl UITextInput for TextView {
        #[method_id(textInRange:)]
        fn text_in_range(&self, range: &UITextRange) -> Option<Retained<NSString>> {
            self.read(|f| NSString::from_str(&f.text(indices(range)).0))
        }

        #[method(replaceRange:withText:)]
        fn replace_range(&self, range: &UITextRange, text: &NSString) {
            self.edit(|f| f.insert(&text.to_string(), Some(indices(range))));
        }

        #[method_id(selectedTextRange)]
        fn selected_text_range(&self) -> Option<Retained<UITextRange>> {
            self.read(|f| text_range(MainThreadMarker::from(self), f.selected()))
        }

        #[method(setSelectedTextRange:)]
        fn set_selected_text_range(&self, range: Option<&UITextRange>) {
            if let Some(range) = range {
                self.edit(|f| if f.selected() == indices(range) { Vec::new() } else { f.select(indices(range)) });
            }
        }

        #[method_id(markedTextRange)]
        fn marked_text_range(&self) -> Option<Retained<UITextRange>> {
            self.read(Field::marked).flatten().map(|m| text_range(MainThreadMarker::from(self), m))
        }

        #[method_id(markedTextStyle)]
        fn marked_text_style(&self) -> Option<Retained<NSDictionary<NSAttributedStringKey, AnyObject>>> {
            None
        }

        #[method(setMarkedTextStyle:)]
        fn set_marked_text_style(&self, _style: Option<&NSDictionary<NSAttributedStringKey, AnyObject>>) {}

        #[method(setMarkedText:selectedRange:)]
        fn set_marked_text(&self, text: Option<&NSString>, selected: NSRange) {
            let text = text.map(|t| t.to_string()).unwrap_or_default();
            self.edit(|f| f.mark(&text, some_range(selected).unwrap_or(0..0), None));
        }

        #[method(unmarkText)]
        fn unmark_text(&self) {
            self.edit(Field::unmark);
        }

        #[method_id(beginningOfDocument)]
        fn beginning_of_document(&self) -> Retained<UITextPosition> {
            position(MainThreadMarker::from(self), 0)
        }

        #[method_id(endOfDocument)]
        fn end_of_document(&self) -> Retained<UITextPosition> {
            position(MainThreadMarker::from(self), self.length())
        }

        #[method_id(textRangeFromPosition:toPosition:)]
        fn range_between(&self, from: &UITextPosition, to: &UITextPosition) -> Option<Retained<UITextRange>> {
            let (from, to) = (index(from), index(to));
            Some(text_range(MainThreadMarker::from(self), from.min(to)..from.max(to)))
        }

        #[method_id(positionFromPosition:offset:)]
        fn position_from(&self, from: &UITextPosition, offset: isize) -> Option<Retained<UITextPosition>> {
            self.moved(from, offset)
        }

        #[method_id(positionFromPosition:inDirection:offset:)]
        fn position_towards(
            &self,
            from: &UITextPosition,
            direction: UITextLayoutDirection,
            offset: isize,
        ) -> Option<Retained<UITextPosition>> {
            self.moved(from, if is_back(direction) { -offset } else { offset })
        }

        #[method(comparePosition:toPosition:)]
        fn compare(&self, a: &UITextPosition, b: &UITextPosition) -> NSComparisonResult {
            index(a).cmp(&index(b)).into()
        }

        #[method(offsetFromPosition:toPosition:)]
        fn offset_between(&self, from: &UITextPosition, to: &UITextPosition) -> isize {
            index(to) as isize - index(from) as isize
        }

        #[method_id(inputDelegate)]
        fn input_delegate(&self) -> Option<Retained<ProtocolObject<dyn UITextInputDelegate>>> {
            self.delegate()
        }

        #[method(setInputDelegate:)]
        fn set_input_delegate(&self, delegate: Option<&ProtocolObject<dyn UITextInputDelegate>>) {
            // It is taken back when the focus goes elsewhere.
            // SAFETY: a valid object, which is retained.
            let new = delegate.and_then(|d| unsafe { Retained::retain(std::ptr::from_ref(d).cast_mut()) });
            self.ivars().delegate.replace(new);
        }

        #[method_id(tokenizer)]
        fn tokenizer(&self) -> Retained<ProtocolObject<dyn UITextInputTokenizer>> {
            let tokenizer = self.ivars().tokenizer.get_or_init(|| {
                // SAFETY: this is a text input, and lives as long as the tokenizer.
                unsafe {
                    UITextInputStringTokenizer::initWithTextInput(MainThreadMarker::from(self).alloc(), self)
                }
            });
            ProtocolObject::from_retained(tokenizer.clone())
        }

        #[method_id(positionWithinRange:farthestInDirection:)]
        fn farthest(&self, range: &UITextRange, direction: UITextLayoutDirection) -> Option<Retained<UITextPosition>> {
            let range = indices(range);
            let end = if is_back(direction) { range.start } else { range.end };
            Some(position(MainThreadMarker::from(self), end))
        }

        #[method_id(characterRangeByExtendingPosition:inDirection:)]
        fn extended(&self, from: &UITextPosition, direction: UITextLayoutDirection) -> Option<Retained<UITextRange>> {
            let from = index(from);
            let range = if is_back(direction) { 0..from } else { from..self.length().max(from) };
            Some(text_range(MainThreadMarker::from(self), range))
        }

        #[method(baseWritingDirectionForPosition:inDirection:)]
        fn writing_direction(&self, _: &UITextPosition, _: UITextStorageDirection) -> NSWritingDirection {
            NSWritingDirection::Natural
        }

        #[method(setBaseWritingDirection:forRange:)]
        fn set_writing_direction(&self, _: NSWritingDirection, _: &UITextRange) {}

        #[method(firstRectForRange:)]
        fn first_rect(&self, range: &UITextRange) -> CGRect {
            let caret = self.caret();
            let range = indices(range);
            let composing = self.read(Field::marked).flatten();
            if range.is_empty() || composing.is_some_and(|c| c.start <= range.start && range.end <= c.end) {
                return caret;
            }
            // The system wants to highlight a word that it is about to correct. Only the program knows where that is, so it does so where nobody sees it.
            CGRect::new(CGPoint::new(-1e4, -1e4), caret.size)
        }

        #[method(caretRectForPosition:)]
        fn caret_rect(&self, _position: &UITextPosition) -> CGRect {
            self.caret()
        }

        #[method_id(selectionRectsForRange:)]
        fn selection_rects(&self, _range: &UITextRange) -> Retained<NSArray<UITextSelectionRect>> {
            // The program draws the selection.
            NSArray::new()
        }

        #[method_id(closestPositionToPoint:)]
        fn closest(&self, _point: CGPoint) -> Option<Retained<UITextPosition>> {
            self.read(|f| position(MainThreadMarker::from(self), f.selected().end))
        }

        #[method_id(closestPositionToPoint:withinRange:)]
        fn closest_within(&self, _point: CGPoint, range: &UITextRange) -> Option<Retained<UITextPosition>> {
            let range = indices(range);
            self.read(|f| position(MainThreadMarker::from(self), f.selected().end.clamp(range.start, range.end)))
        }

        #[method_id(characterRangeAtPoint:)]
        fn character_at(&self, _point: CGPoint) -> Option<Retained<UITextRange>> {
            None
        }
    }
);

fn is_back(direction: UITextLayoutDirection) -> bool {
    matches!(
        direction,
        UITextLayoutDirection::Left | UITextLayoutDirection::Up
    )
}

fn content_type(purpose: Purpose) -> Option<Retained<UITextContentType>> {
    // SAFETY: constants of the system.
    let name = unsafe {
        match purpose {
            Purpose::Email => UITextContentTypeEmailAddress,
            Purpose::Url => UITextContentTypeURL,
            Purpose::Phone => UITextContentTypeTelephoneNumber,
            Purpose::Password => UITextContentTypePassword,
            Purpose::OneTimeCode => UITextContentTypeOneTimeCode,
            Purpose::Name => UITextContentTypeName,
            Purpose::Username => UITextContentTypeUsername,
            Purpose::GivenName => UITextContentTypeGivenName,
            Purpose::FamilyName => UITextContentTypeFamilyName,
            Purpose::Organization => UITextContentTypeOrganizationName,
            Purpose::Street => UITextContentTypeStreetAddressLine1,
            Purpose::City => UITextContentTypeAddressCity,
            Purpose::Region => UITextContentTypeAddressState,
            Purpose::PostalCode => UITextContentTypePostalCode,
            Purpose::Country => UITextContentTypeCountryName,
            Purpose::CardNumber => UITextContentTypeCreditCardNumber,
            Purpose::Text | Purpose::Number | Purpose::Decimal | Purpose::Search => return None,
            // The system has names for these since iOS 17 only, and wouldn't start the program before that.
            Purpose::CardName | Purpose::CardExpiry | Purpose::CardCode => return None,
        }
    };
    Some(NSString::from_str(&name.to_string()))
}

impl TextView {
    pub(super) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc().set_ivars(TextState::default());
        // Assistive technology passes over views without any size. Nothing is drawn in it, and touches go on to the view around it.
        let frame = CGRect::new(CGPoint::ZERO, CGSize::new(1.0, 1.0));
        // SAFETY: the initializer of the class that is extended.
        unsafe { msg_send_id![super(this), initWithFrame: frame] }
    }

    /// Assistive technology hears from this view what is written while it has the keys, and from the field of the program otherwise.
    fn tell_who_types(&self) {
        #[cfg(feature = "accessibility")]
        if let Some(window) = self.window() {
            window.tell_who_types();
        }
    }

    /// This item has the focus in the first tree that the system gets.
    #[cfg(feature = "accessibility")]
    pub(super) fn set_first_item(&self, item: accesskit::NodeId) {
        if let Some(window) = self.window() {
            window.set_first_item(item);
        }
    }

    /// It gets the keys for a field of the program.
    #[cfg(feature = "accessibility")]
    pub(super) fn is_typing(&self) -> bool {
        // SAFETY: a plain query.
        self.ivars().field.borrow().is_some() && unsafe { self.isFirstResponder() }
    }

    fn window(&self) -> Option<Rc<Window>> {
        self.ivars().window.get()?.upgrade()
    }

    fn read<R>(&self, f: impl FnOnce(&Field) -> R) -> Option<R> {
        self.ivars().field.borrow().as_ref().map(f)
    }

    fn purpose(&self) -> Purpose {
        self.read(|f| f.input().purpose).unwrap_or_default()
    }

    fn enter_submits(&self) -> bool {
        let is_so = |f: &Field| f.input().multiline && f.input().enter_submits;
        self.read(is_so).unwrap_or_default()
    }

    fn length(&self) -> usize {
        self.read(Field::len).unwrap_or(0)
    }

    fn moved(&self, from: &UITextPosition, offset: isize) -> Option<Retained<UITextPosition>> {
        let to = index(from)
            .checked_add_signed(offset)
            .filter(|&to| to <= self.length())?;
        Some(position(MainThreadMarker::from(self), to))
    }

    /// Where the caret is, here. This view is in the upper left corner.
    fn caret(&self) -> CGRect {
        let caret = self.read(|f| f.input().caret).unwrap_or_default();
        CGRect::new(
            CGPoint::new(caret.x.into(), caret.y.into()),
            CGSize::new(caret.width.into(), caret.height.into()),
        )
    }

    fn delegate(&self) -> Option<Retained<ProtocolObject<dyn UITextInputDelegate>>> {
        let delegate = self.ivars().delegate.borrow();
        // SAFETY: a valid object, which is retained.
        delegate
            .as_ref()
            .and_then(|d| unsafe { Retained::retain(Retained::as_ptr(d).cast_mut()) })
    }

    /// Changes the field and tells the program.
    fn edit(&self, change: impl FnOnce(&mut Field) -> Vec<Ime>) {
        let events = self
            .ivars()
            .field
            .borrow_mut()
            .as_mut()
            .map(change)
            .unwrap_or_default();
        self.send(events.into_iter().map(Event::Ime));
    }

    fn send(&self, events: impl IntoIterator<Item = Event>) {
        let Some(window) = self.window() else { return };
        let before = self.ivars().typing.replace(true);
        for event in events {
            window.event(event);
        }
        self.ivars().typing.set(before);
    }

    /// A key of the on-screen keyboard, or one that the text system gave back.
    fn tap(&self, named: NamedKey, physical: Physical) {
        let key = |pressed| {
            Event::Key(Key {
                named,
                ..keys::plain(physical, Modifiers::default(), pressed, now())
            })
        };
        self.send([key(true), key(false)]);
    }

    fn on_presses(&self, presses: &NSSet<UIPress>, pressed: bool, pass_on: impl FnOnce()) {
        let Some(window) = self.window() else { return };
        if self.ivars().field.borrow().is_none() {
            window.on_presses(presses, pressed, false);
            return;
        }
        let composing = self.read(Field::is_composing).unwrap_or(false);
        if !window.on_presses(presses, pressed, true) || composing {
            window.pass_presses(pass_on);
        }
    }

    pub(super) fn is_composing(&self) -> bool {
        self.read(Field::is_composing).unwrap_or(false)
    }

    /// The user touched the program, so if there is a text field it wants the keyboard.
    pub(super) fn touched(&self) {
        self.ivars().dismissed.set(false);
    }

    /// The program has a field, or another state of it, or none. True if this view needs the focus.
    pub(super) fn set_field(&self, input: Option<TextInput>) {
        let state = self.ivars();
        let Some(input) = input else {
            let gone = state.field.take();
            if gone.is_some() {
                state.leaving.set(true);
                // Its successor in the focus takes it.
                if let Some(window) = self.window() {
                    window.take_keys();
                }
                state.leaving.set(false);
            }
            state.dismissed.set(false);
            return;
        };
        let known = state.field.borrow().is_some();
        let other_kind = self.purpose() != input.purpose;
        let mut surprise = false;
        if known && !other_kind {
            // It asks for the old state before a change.
            let changes = self.read(|f| {
                let old = f.input();
                (old.text != input.text, old.selected() != input.selected())
            });
            surprise = changes.is_some_and(|c| c.0 || c.1) && !state.typing.get();
        }
        let delegate = self.delegate().filter(|_| surprise);
        // SAFETY: this is a text input.
        unsafe {
            if let Some(d) = &delegate {
                let () = msg_send![d, textWillChange: self];
                let () = msg_send![d, selectionWillChange: self];
            }
        }
        {
            let mut field = state.field.borrow_mut();
            match field.as_mut().filter(|_| !other_kind) {
                Some(field) => {
                    field.update(input);
                }
                None => *field = Some(Field::new(input)),
            }
        }
        // SAFETY: as above. Both do nothing without a need.
        unsafe {
            if let Some(d) = &delegate {
                let () = msg_send![d, selectionDidChange: self];
                let () = msg_send![d, textDidChange: self];
            }
            if known && other_kind {
                self.reloadInputViews();
            }
            if !self.isFirstResponder() && !state.dismissed.get() {
                self.becomeFirstResponder();
            }
        }
    }
}
