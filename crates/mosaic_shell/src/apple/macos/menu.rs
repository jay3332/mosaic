//! The menu every program has, whose keys work in all windows, and those that a program has besides.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSProcessInfo, NSString};

use crate::{MenuEntry, MenuItem, MenuKeys};

/// What belongs to the program.
#[derive(Default)]
struct Own {
    /// Each with the menu that it is in.
    items: Vec<(Retained<NSMenu>, Retained<NSMenuItem>)>,
    /// The keys of all that can be chosen, as the system writes them.
    keys: Vec<(String, NSEventModifierFlags)>,
}

thread_local! {
    static OWN: RefCell<Own> = RefCell::default();
}

/// Those that matter for a shortcut.
const HELD: usize = NSEventModifierFlags::NSEventModifierFlagCommand.0
    | NSEventModifierFlags::NSEventModifierFlagShift.0
    | NSEventModifierFlags::NSEventModifierFlagOption.0
    | NSEventModifierFlags::NSEventModifierFlagControl.0;

/// Whether an event has the keys of something in the program's own menus.
pub(super) fn has_keys(event: &NSEvent) -> bool {
    if !super::is_key_down(event) {
        return false;
    }
    OWN.with_borrow(|own| {
        if own.keys.is_empty() {
            return false;
        }
        // SAFETY: plain queries of an event that is one of a key.
        let (text, held) = unsafe { (event.charactersIgnoringModifiers(), event.modifierFlags()) };
        let text = text.map_or(String::new(), |text| text.to_string().to_lowercase());
        let is_it = |(key, flags): &(String, NSEventModifierFlags)| {
            *key == text && flags.0 == held.0 & HELD
        };
        own.keys.iter().any(is_it)
    })
}

/// Puts the program's menus in the place of those from before.
pub(super) fn set(mtm: MainThreadMarker, app: &NSApplication, entries: &[MenuEntry]) {
    // SAFETY: the menus are those that `create` has made, and only used here, on the main thread.
    let parts = unsafe {
        let bar = app.mainMenu();
        let program = bar
            .as_ref()
            .and_then(|bar| bar.itemAtIndex(0))
            .and_then(|item| item.submenu());
        bar.zip(program)
    };
    let Some((bar, program)) = parts else {
        return;
    };
    let mut own = Own::default();
    // The menus that are open in the list, each with what is in front of its next entry.
    let mut open = vec![(bar, 1)];
    let add =
        |own: &mut Own, menu: &Retained<NSMenu>, at: &mut isize, item: Retained<NSMenuItem>| {
            // SAFETY: the place is one of the menu: it counts what was put there.
            unsafe { menu.insertItem_atIndex(&item, *at) };
            *at += 1;
            own.items.push((menu.clone(), item));
        };
    OWN.with_borrow_mut(|before| {
        for (menu, item) in before.items.drain(..).rev() {
            // SAFETY: it was put into this menu, and nobody else takes something out.
            unsafe { menu.removeItem(&item) };
        }
    });
    // Below what the program says about itself, and the line there.
    let mut settings_at = 2;
    for entry in entries {
        let is_inner = open.len() > 1;
        let Some((menu, at)) = open.last_mut() else {
            break;
        };
        match entry {
            MenuEntry::Begin(title) => {
                let inner = self::menu(mtm, title);
                // SAFETY: a plain setting: the program says what can be chosen.
                unsafe { inner.setAutoenablesItems(false) };
                let holder = item(mtm, title, None, "");
                holder.setSubmenu(Some(&inner));
                add(&mut own, menu, at, holder);
                open.push((inner, 0));
            }
            MenuEntry::End if is_inner => drop(open.pop()),
            MenuEntry::End => {}
            MenuEntry::Line => add(&mut own, menu, at, NSMenuItem::separatorItem(mtm)),
            MenuEntry::Item(one) => {
                let made = own_item(mtm, one, &mut own.keys);
                add(&mut own, menu, at, made);
            }
            MenuEntry::Settings(one) => {
                let made = own_item(mtm, one, &mut own.keys);
                add(&mut own, &program, &mut settings_at, made);
                add(
                    &mut own,
                    &program,
                    &mut settings_at,
                    NSMenuItem::separatorItem(mtm),
                );
            }
        }
    }
    OWN.set(own);
}

fn own_item(
    mtm: MainThreadMarker,
    one: &MenuItem,
    all: &mut Vec<(String, NSEventModifierFlags)>,
) -> Retained<NSMenuItem> {
    let keys = one.keys.as_ref().and_then(written);
    let (key, flags) = keys.unwrap_or((String::new(), NSEventModifierFlags(0)));
    // The delegate of the application hears it, as nothing before it in the chain has this method.
    let action = one.enabled.then_some(sel!(mosaicMenu:));
    let made = item(mtm, &one.title, action, &key);
    made.setKeyEquivalentModifierMask(flags);
    // SAFETY: plain settings.
    unsafe {
        made.setTag(one.number as isize);
        made.setEnabled(one.enabled);
    }
    if !key.is_empty() {
        all.push((key, flags));
    }
    made
}

/// Keys as the system has them for menus. Nothing for a key that it has no letter for.
fn written(keys: &MenuKeys) -> Option<(String, NSEventModifierFlags)> {
    let mut letters = keys.key.chars();
    let letter = match (letters.next()?, letters.next()) {
        (one, None) => one,
        // The numbers are those of `NSEvent.h`.
        _ => match keys.key.as_str() {
            "enter" => '\r',
            "tab" => '\t',
            "space" => ' ',
            "escape" => '\u{1b}',
            "backspace" => '\u{8}',
            "delete" => '\u{f728}',
            "up" => '\u{f700}',
            "down" => '\u{f701}',
            "left" => '\u{f702}',
            "right" => '\u{f703}',
            "home" => '\u{f729}',
            "end" => '\u{f72b}',
            "page_up" => '\u{f72c}',
            "page_down" => '\u{f72d}',
            name => {
                let number: u32 = name.strip_prefix('f')?.parse().ok()?;
                char::from_u32(0xf703 + number).filter(|_| (1..=12).contains(&number))?
            }
        },
    };
    let mut flags = 0;
    for (held, flag) in [
        (
            keys.command,
            NSEventModifierFlags::NSEventModifierFlagCommand,
        ),
        (keys.shift, NSEventModifierFlags::NSEventModifierFlagShift),
        (keys.alt, NSEventModifierFlags::NSEventModifierFlagOption),
    ] {
        flags |= if held { flag.0 } else { 0 };
    }
    Some((letter.to_string(), NSEventModifierFlags(flags)))
}

/// Fills the menu bar: the program's own menu, and one for its windows. Everything else is up to the program, which hears of all other keys.
pub(super) fn create(mtm: MainThreadMarker, app: &NSApplication, name: &str) {
    let name = if name.is_empty() {
        NSProcessInfo::processInfo().processName().to_string()
    } else {
        name.to_owned()
    };
    let program = menu(mtm, &name);
    let services = menu(mtm, "Services");
    program.addItem(&item(
        mtm,
        &format!("About {name}"),
        Some(sel!(orderFrontStandardAboutPanel:)),
        "",
    ));
    program.addItem(&NSMenuItem::separatorItem(mtm));
    let services_item = item(mtm, "Services", None, "");
    services_item.setSubmenu(Some(&services));
    program.addItem(&services_item);
    program.addItem(&NSMenuItem::separatorItem(mtm));
    program.addItem(&item(mtm, &format!("Hide {name}"), Some(sel!(hide:)), "h"));
    let others = item(mtm, "Hide Others", Some(sel!(hideOtherApplications:)), "h");
    others.setKeyEquivalentModifierMask(
        NSEventModifierFlags::NSEventModifierFlagOption
            | NSEventModifierFlags::NSEventModifierFlagCommand,
    );
    program.addItem(&others);
    program.addItem(&item(
        mtm,
        "Show All",
        Some(sel!(unhideAllApplications:)),
        "",
    ));
    program.addItem(&NSMenuItem::separatorItem(mtm));
    program.addItem(&item(
        mtm,
        &format!("Quit {name}"),
        Some(sel!(terminate:)),
        "q",
    ));

    let window = menu(mtm, "Window");
    // As the button in the title bar: the program decides whether the window goes.
    window.addItem(&item(mtm, "Close", Some(sel!(performClose:)), "w"));
    window.addItem(&item(mtm, "Minimize", Some(sel!(performMiniaturize:)), "m"));
    window.addItem(&item(mtm, "Zoom", Some(sel!(performZoom:)), ""));
    window.addItem(&NSMenuItem::separatorItem(mtm));
    window.addItem(&item(
        mtm,
        "Bring All to Front",
        Some(sel!(arrangeInFront:)),
        "",
    ));

    let bar = NSMenu::new(mtm);
    for menu in [&program, &window] {
        let item = NSMenuItem::new(mtm);
        item.setSubmenu(Some(menu));
        bar.addItem(&item);
    }
    app.setMainMenu(Some(&bar));
    // SAFETY: both menus are in the bar.
    unsafe {
        app.setServicesMenu(Some(&services));
        app.setWindowsMenu(Some(&window));
    }
}

fn menu(mtm: MainThreadMarker, title: &str) -> Retained<NSMenu> {
    // SAFETY: a plain title.
    unsafe { NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(title)) }
}

/// An item, with the key that chooses it together with Command.
fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    let (title, key) = (NSString::from_str(title), NSString::from_str(key));
    // SAFETY: the actions are those of the system, which take the item.
    unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &title, action, &key) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_letters() {
        let keys = |key: &str| MenuKeys {
            command: true,
            shift: true,
            alt: false,
            key: key.to_owned(),
        };
        let flags = NSEventModifierFlags::NSEventModifierFlagCommand.0
            | NSEventModifierFlags::NSEventModifierFlagShift.0;
        for (key, letter) in [
            ("n", Some("n")),
            ("f5", Some("\u{f708}")),
            ("f13", None),
            ("odd", None),
        ] {
            let made = written(&keys(key)).map(|(text, held)| (text, held.0));
            assert_eq!(made, letter.map(|text| (text.to_owned(), flags)), "{key}");
        }
    }
}
