//! The menu every program has. Its keys work in all windows.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSProcessInfo, NSString};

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
