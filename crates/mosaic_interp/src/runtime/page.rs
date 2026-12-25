//! What components say about the page that they are shown on. A window only needs the title, and everything else is for whoever writes the
//! page into a file.

use std::rc::{Rc, Weak};

use mosaic_scene::Str;

use super::Runtime;
use crate::instance::Scope;
use crate::views::scopes_in;
use crate::{Trap, Value};

/// The title of a window that a component gives.
pub(super) struct Titled {
    pub text: Str,
    by: Weak<Scope>,
    /// When its code ran last.
    seen: u64,
}

impl Runtime {
    /// Tells the title of each window for which it is another one now. Of several components, the last one in the order of the tree counts.
    pub(super) fn say_titles(&mut self) -> Result<(), Trap> {
        if self.titled.is_empty() {
            return Ok(());
        }
        let titled: Vec<Rc<Scope>> = self.titled.iter().filter_map(Weak::upgrade).collect();
        let titled: Vec<Rc<Scope>> = titled.into_iter().filter(|by| !by.gone.get()).collect();
        for window in 0..self.windows.len() {
            if self.windows[window].top.is_none() {
                continue;
            }
            let last = last_in(&titled, window);
            match last {
                Some(by) => self.say_title(window, by)?,
                None => self.forget_title(window)?,
            }
        }
        // Those that are gone are needed once: when the last one goes, the window has its own title again.
        self.titled = titled.iter().map(Rc::downgrade).collect();
        Ok(())
    }

    /// The title that the components in a window say, or an empty text.
    pub(crate) fn title(&mut self, window: u32) -> Result<Value, Trap> {
        self.follow_test()?;
        let titled: Vec<Rc<Scope>> = self.titled.iter().filter_map(Weak::upgrade).collect();
        let titled: Vec<Rc<Scope>> = titled.into_iter().filter(|by| !by.gone.get()).collect();
        let Some(by) = last_in(&titled, window as usize).cloned() else {
            return Ok("".into());
        };
        let plan = by.plan.clone();
        let title = plan.title.as_ref().expect("it says a title");
        self.evaluate(&title.code, &by)
    }

    fn say_title(&mut self, window: usize, by: &Rc<Scope>) -> Result<(), Trap> {
        let plan = by.plan.clone();
        let Some(title) = &plan.title else {
            return Ok(());
        };
        let seen = match &self.windows[window].title {
            Some(known) if known.by.ptr_eq(&Rc::downgrade(by)) => Some(known.seen),
            _ => None,
        };
        if let Some(seen) = seen
            && !self.has_changed(by, &title.deps, seen)?
        {
            return Ok(());
        }
        let text = self.evaluate(&title.code, by)?.as_str().clone();
        let known = Titled {
            text: text.clone(),
            by: Rc::downgrade(by),
            seen: self.now.now(),
        };
        let before = self.windows[window].title.replace(known);
        if before.is_none_or(|before| before.text != text) {
            self.platform.set_title(window as u32, text.as_str());
        }
        Ok(())
    }

    /// Nobody in the window gives it a title any more.
    fn forget_title(&mut self, window: usize) -> Result<(), Trap> {
        if self.windows[window].title.take().is_some() {
            let own = self.own_title(window as u32)?;
            self.platform.set_title(window as u32, &own);
        }
        Ok(())
    }

    /// Before the program was changed, a component gave the window its title. If none does any more, the window has its own again.
    pub(super) fn give_title_back(&mut self, window: u32) {
        if self.stopped.is_none()
            && self.windows[window as usize].title.is_none()
            && let Ok(own) = self.own_title(window)
        {
            self.platform.set_title(window, &own);
        }
    }

    /// The title of a window for which no component gives one: its own, or that of the app.
    fn own_title(&mut self, window: u32) -> Result<String, Trap> {
        let info = self.window_info(window)?;
        let own = info.args.iter().find(|(name, _)| name.as_str() == "title");
        if let Some((_, Value::Str(title))) = own {
            return Ok(title.to_string());
        }
        let app = self.program.app.as_ref();
        Ok(app.map(|app| app.title.clone()).unwrap_or_default())
    }
}

/// Of those that say a title, the last one in a window that knows its title.
fn last_in(titled: &[Rc<Scope>], window: usize) -> Option<&Rc<Scope>> {
    let says = |by: &&Rc<Scope>| {
        let inst = by.inst();
        let waits = by.plan.title.as_ref().is_some_and(|title| title.waits);
        inst.window as usize == window && !(waits && !inst.is_sized.get())
    };
    let mut here = titled.iter().filter(says);
    match (here.next(), here.next()) {
        (one, None) => one,
        (Some(one), Some(two)) => [one, two]
            .into_iter()
            .chain(here)
            .max_by_key(|by| place(by)),
        (None, Some(_)) => None,
    }
}

/// Where something is in the tree: its place in what it is shown in, after the place of that. So a component comes before what is in it.
fn place(of: &Rc<Scope>) -> Vec<usize> {
    let mut places = Vec::new();
    let mut at = of.clone();
    loop {
        let above = at.above.borrow().upgrade();
        let Some(above) = above else { break };
        let inside = scopes_in(&above);
        places.push(
            inside
                .iter()
                .position(|inner| Rc::ptr_eq(inner, &at))
                .unwrap_or(0),
        );
        at = above;
    }
    places.reverse();
    places
}
