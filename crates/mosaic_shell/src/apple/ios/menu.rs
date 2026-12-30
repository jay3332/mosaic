//! The menus of the program, which an iPad shows with a keyboard: as long as somebody holds Command, and on newer ones in a bar at the top.

use std::cell::RefCell;
use std::slice::Iter;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::sel;
use objc2_foundation::{MainThreadMarker, NSArray, NSCopying, NSNumber, NSString};
use objc2_ui_kit::{
    UICommand, UIKeyCommand, UIKeyInputDownArrow, UIKeyInputEnd, UIKeyInputEscape, UIKeyInputHome,
    UIKeyInputLeftArrow, UIKeyInputPageDown, UIKeyInputPageUp, UIKeyInputRightArrow,
    UIKeyInputUpArrow, UIKeyModifierFlags, UIMenu, UIMenuApplication, UIMenuBuilder, UIMenuEdit,
    UIMenuElement, UIMenuElementAttributes, UIMenuFile, UIMenuFormat, UIMenuHelp, UIMenuOptions,
    UIMenuPreferences, UIMenuRoot, UIMenuSystem, UIMenuView, UIMenuWindow,
};

use crate::{MenuEntry, MenuItem, MenuKeys};

thread_local! {
    static OWN: RefCell<Vec<MenuEntry>> = const { RefCell::new(Vec::new()) };
}

/// The system asks for the menus again, some time later.
pub(super) fn set(mtm: MainThreadMarker, entries: &[MenuEntry]) {
    OWN.set(entries.to_vec());
    // SAFETY: on the main thread.
    unsafe { UIMenuSystem::mainSystem(mtm).setNeedsRebuild() };
}

/// Puts the program's menus into those of the system, in front of the one for windows. What a program has for a menu that is there, such as Edit,
/// comes first in that.
pub(super) fn build(mtm: MainThreadMarker, builder: &ProtocolObject<dyn UIMenuBuilder>) {
    let entries = OWN.with_borrow(Clone::clone);
    // SAFETY: on the main thread, with a builder that is valid during the call. Places are only named after a look whether they are there, because
    // the system stops the program otherwise.
    unsafe {
        if builder.system() != UIMenuSystem::mainSystem(mtm) {
            return;
        }
        let has = |place| builder.menuForIdentifier(place).is_some();
        let known = [
            ("File", UIMenuFile),
            ("Edit", UIMenuEdit),
            ("View", UIMenuView),
            ("Format", UIMenuFormat),
            ("Window", UIMenuWindow),
            ("Help", UIMenuHelp),
        ];
        let mut rest = entries.iter();
        while let Some(entry) = rest.next() {
            match entry {
                MenuEntry::Begin(title) => {
                    let inside = content(mtm, &mut rest);
                    let place = known
                        .iter()
                        .find(|(name, place)| name == title && has(place));
                    if let Some((_, place)) = place {
                        let part = menu(mtm, "", UIMenuOptions::DisplayInline, &inside);
                        builder.insertChildMenu_atStartOfMenuForIdentifier(&part, place);
                        continue;
                    }
                    let new = menu(mtm, title, UIMenuOptions(0), &inside);
                    if has(UIMenuWindow) {
                        builder.insertSiblingMenu_beforeMenuForIdentifier(&new, UIMenuWindow);
                    } else {
                        builder.insertChildMenu_atEndOfMenuForIdentifier(&new, UIMenuRoot);
                    }
                }
                MenuEntry::Settings(one) => {
                    let part = [command(mtm, one)];
                    let part = menu(mtm, "", UIMenuOptions::DisplayInline, &part);
                    if has(UIMenuPreferences) {
                        builder.replaceMenuForIdentifier_withMenu(UIMenuPreferences, &part);
                    } else if has(UIMenuApplication) {
                        builder.insertChildMenu_atEndOfMenuForIdentifier(&part, UIMenuApplication);
                    }
                }
                MenuEntry::Item(_) | MenuEntry::Line | MenuEntry::End => {}
            }
        }
    }
}

/// What is in a menu, up to its end. The system draws lines around menus that are shown inside of others.
fn content(mtm: MainThreadMarker, rest: &mut Iter<'_, MenuEntry>) -> Vec<Retained<UIMenuElement>> {
    let mut groups = vec![Vec::new()];
    while let Some(entry) = rest.next() {
        let one = match entry {
            MenuEntry::End => break,
            MenuEntry::Line => {
                groups.push(Vec::new());
                continue;
            }
            MenuEntry::Begin(title) => {
                let inside = content(mtm, rest);
                Retained::into_super(menu(mtm, title, UIMenuOptions(0), &inside))
            }
            MenuEntry::Item(one) | MenuEntry::Settings(one) => command(mtm, one),
        };
        if let Some(group) = groups.last_mut() {
            group.push(one);
        }
    }
    if groups.len() == 1 {
        return groups.remove(0);
    }
    let groups = groups.iter().filter(|group| !group.is_empty());
    groups
        .map(|group| Retained::into_super(menu(mtm, "", UIMenuOptions::DisplayInline, group)))
        .collect()
}

fn menu(
    mtm: MainThreadMarker,
    title: &str,
    options: UIMenuOptions,
    inside: &[Retained<UIMenuElement>],
) -> Retained<UIMenu> {
    let inside: Vec<&UIMenuElement> = inside.iter().map(|one| &**one).collect();
    // SAFETY: on the main thread. The system makes up a name for it.
    unsafe {
        UIMenu::menuWithTitle_image_identifier_options_children(
            &NSString::from_str(title),
            None,
            None,
            options,
            &NSArray::from_slice(&inside),
            mtm,
        )
    }
}

fn command(mtm: MainThreadMarker, one: &MenuItem) -> Retained<UIMenuElement> {
    let title = NSString::from_str(&one.title);
    // The delegate of the application hears it, as nothing before it in the chain has this method.
    let action = sel!(mosaicMenu:);
    let number = NSNumber::new_u32(one.number);
    let attributes = match one.enabled && !one.behind {
        true => UIMenuElementAttributes(0),
        false => UIMenuElementAttributes::Disabled,
    };
    // SAFETY: on the main thread, and a number is something that a property list can have.
    unsafe {
        let command: Retained<UICommand> = match one.keys.as_ref().and_then(written) {
            Some((input, held)) => Retained::into_super(
                UIKeyCommand::commandWithTitle_image_action_input_modifierFlags_propertyList(
                    &title,
                    None,
                    action,
                    &input,
                    held,
                    Some(&number),
                    mtm,
                ),
            ),
            None => UICommand::commandWithTitle_image_action_propertyList(
                &title,
                None,
                action,
                Some(&number),
                mtm,
            ),
        };
        command.setAttributes(attributes);
        Retained::into_super(command)
    }
}

/// Keys as the system has them for menus. Nothing for a key that it has no name for.
fn written(keys: &MenuKeys) -> Option<(Retained<NSString>, UIKeyModifierFlags)> {
    let mut letters = keys.key.chars();
    let is_letter = letters.next().is_some() && letters.next().is_none();
    // SAFETY: constants of the system.
    let input = unsafe {
        match keys.key.as_str() {
            letter if is_letter => NSString::from_str(letter),
            "enter" => NSString::from_str("\r"),
            "tab" => NSString::from_str("\t"),
            "space" => NSString::from_str(" "),
            "backspace" => NSString::from_str("\u{8}"),
            "escape" => UIKeyInputEscape.copy(),
            "up" => UIKeyInputUpArrow.copy(),
            "down" => UIKeyInputDownArrow.copy(),
            "left" => UIKeyInputLeftArrow.copy(),
            "right" => UIKeyInputRightArrow.copy(),
            "home" => UIKeyInputHome.copy(),
            "end" => UIKeyInputEnd.copy(),
            "page_up" => UIKeyInputPageUp.copy(),
            "page_down" => UIKeyInputPageDown.copy(),
            _ => return None,
        }
    };
    let mut held = UIKeyModifierFlags(0);
    for (is_held, flag) in [
        (keys.command, UIKeyModifierFlags::UIKeyModifierCommand),
        (keys.shift, UIKeyModifierFlags::UIKeyModifierShift),
        (keys.alt, UIKeyModifierFlags::UIKeyModifierAlternate),
    ] {
        if is_held {
            held |= flag;
        }
    }
    Some((input, held))
}
