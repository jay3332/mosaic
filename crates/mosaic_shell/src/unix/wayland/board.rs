//! The two places that text is pasted from: the clipboard, and what is selected with the mouse. Their protocols have the same messages under
//! other names and numbers.

use std::rc::Rc;

use super::ffi::{Arg, Connection, Incoming, Interface, Proxy};
use super::protocol::*;
use super::window::text as c_text;
use crate::platform::exchange::Copied;
use crate::platform::{MARK, now};

/// How long the program lives on when it ends just after copying, so that a clipboard manager gets it, in milliseconds.
const LINGER: f64 = 500.0;

/// The messages of one of the protocols.
pub(super) struct Messages {
    device: &'static Interface,
    source: &'static Interface,
    create_source: u32,
    get_device: u32,
    set_selection: u32,
    /// The request that ends a device, and the version that has it.
    leave: (u32, u32),
    offer: u32,
    pub(super) receive: u32,
    destroy_source: u32,
    destroy_offer: u32,
    pub(super) on_send: u32,
    pub(super) on_cancelled: u32,
}

pub(super) static CLIPBOARD: Messages = Messages {
    device: &WL_DATA_DEVICE,
    source: &WL_DATA_SOURCE,
    create_source: wl_data_device_manager::CREATE_DATA_SOURCE,
    get_device: wl_data_device_manager::GET_DATA_DEVICE,
    set_selection: wl_data_device::SET_SELECTION,
    leave: (wl_data_device::RELEASE, 2),
    offer: wl_data_source::OFFER,
    receive: wl_data_offer::RECEIVE,
    destroy_source: wl_data_source::DESTROY,
    destroy_offer: wl_data_offer::DESTROY,
    on_send: wl_data_source::ON_SEND,
    on_cancelled: wl_data_source::ON_CANCELLED,
};

pub(super) static PRIMARY: Messages = Messages {
    device: &ZWP_PRIMARY_SELECTION_DEVICE_V1,
    source: &ZWP_PRIMARY_SELECTION_SOURCE_V1,
    create_source: zwp_primary_selection_device_manager_v1::CREATE_SOURCE,
    get_device: zwp_primary_selection_device_manager_v1::GET_DEVICE,
    set_selection: zwp_primary_selection_device_v1::SET_SELECTION,
    leave: (zwp_primary_selection_device_v1::DESTROY, 1),
    offer: zwp_primary_selection_source_v1::OFFER,
    receive: zwp_primary_selection_offer_v1::RECEIVE,
    destroy_source: zwp_primary_selection_source_v1::DESTROY,
    destroy_offer: zwp_primary_selection_offer_v1::DESTROY,
    on_send: zwp_primary_selection_source_v1::ON_SEND,
    on_cancelled: zwp_primary_selection_source_v1::ON_CANCELLED,
};

struct Offer {
    proxy: Proxy,
    types: Vec<String>,
}

/// What we have copied.
pub(super) struct Copy {
    pub(super) source: Proxy,
    pub(super) what: Rc<dyn Copied>,
    /// A name among its types that no other copy has.
    mark: String,
    /// Comes when the server has taken or refused it.
    asked: Option<Proxy>,
    /// The server has told us since then what is there.
    settled: bool,
}

/// One of the two places.
pub(super) struct Board {
    pub(super) messages: &'static Messages,
    /// None when the server doesn't have it, or the program hasn't used it.
    pub(super) manager: Option<Proxy>,
    pub(super) device: Option<Proxy>,
    offers: Vec<Offer>,
    /// What is there, from the server.
    pub(super) selection: Option<Proxy>,
    pub(super) copy: Option<Copy>,
    /// The server only takes it as the answer to a key or a button, and there was none yet.
    pub(super) waiting: Option<Rc<dyn Copied>>,
    /// Until when somebody may want what we copied.
    pub(super) wanted: f64,
}

impl Board {
    pub(super) fn new(messages: &'static Messages, manager: Option<Proxy>) -> Self {
        Self {
            messages,
            manager,
            device: None,
            offers: Vec::new(),
            selection: None,
            copy: None,
            waiting: None,
            wanted: 0.0,
        }
    }

    pub(super) fn connect(&mut self, c: &Connection, seat: Proxy) {
        if let (Some(manager), None) = (self.manager, self.device) {
            let args = [Arg::New, Arg::Object(seat)];
            let Messages {
                get_device, device, ..
            } = *self.messages;
            self.device = Some(c.create(manager, get_device, device, &args));
        }
    }

    /// The seat is gone.
    pub(super) fn disconnect(&mut self, c: &Connection) {
        for offer in self.offers.drain(..) {
            c.end(offer.proxy, self.messages.destroy_offer);
        }
        self.drop_copy(c);
        if let Some(device) = self.device {
            let (request, since) = self.messages.leave;
            if c.version(device) >= since {
                c.end(device, request);
            } else {
                c.destroy(device);
            }
        }
        *self = Self::new(self.messages, self.manager);
    }

    pub(super) fn types(&self, offer: Option<Proxy>) -> &[String] {
        let known = self.offers.iter().find(|o| Some(o.proxy) == offer);
        known.map_or(&[], |o| &o.types)
    }

    /// The first of these names that is offered: its place, and how it is written there.
    pub(super) fn find(
        &self,
        offer: Option<Proxy>,
        names: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Option<(usize, &str)> {
        let types = self.types(offer);
        names.into_iter().enumerate().find_map(|(i, name)| {
            let same = |t: &&String| t.eq_ignore_ascii_case(name.as_ref());
            types.iter().find(same).map(|t| (i, &**t))
        })
    }

    /// Destroys an offer, unless something is still read from it.
    pub(super) fn forget_offer(&mut self, c: &Connection, proxy: Option<Proxy>) {
        if let Some(i) = self.offers.iter().position(|o| Some(o.proxy) == proxy) {
            c.end(self.offers.remove(i).proxy, self.messages.destroy_offer);
        }
    }

    /// What is there, if it is ours. The server doesn't say so when it refuses a copy, because somebody has copied something else after our last
    /// key or button.
    pub(super) fn own(&self) -> Option<&Rc<dyn Copied>> {
        let copied = self
            .copy
            .as_ref()
            .filter(|copy| !copy.settled || self.types(self.selection).contains(&copy.mark));
        self.waiting.as_ref().or(copied.map(|copy| &copy.what))
    }

    /// Offers something of ours. `serial` is that of the last key or button.
    pub(super) fn write(&mut self, c: &Connection, what: Rc<dyn Copied>, serial: u32) {
        let (Some(manager), Some(device)) = (self.manager, self.device) else {
            return;
        };
        if serial == 0 {
            self.waiting = Some(what);
            return;
        }
        self.waiting = None;
        let m = self.messages;
        let source = c.create(manager, m.create_source, m.source, &[Arg::New]);
        let mark = format!("{MARK}{:x}", now().to_bits());
        for kind in what.types().into_iter().chain([&*mark]) {
            c.call(source, m.offer, &[Arg::Text(&c_text(kind))]);
        }
        let args = [Arg::Object(source), Arg::Uint(serial)];
        c.call(device, m.set_selection, &args);
        self.wanted = now() + LINGER;
        self.drop_copy(c);
        self.copy = Some(Copy {
            source,
            what,
            mark,
            asked: Some(c.sync()),
            settled: false,
        });
    }

    /// Something else was copied, here or in another program.
    pub(super) fn drop_copy(&mut self, c: &Connection) {
        if let Some(copy) = self.copy.take() {
            c.end(copy.source, self.messages.destroy_source);
            if let Some(asked) = copy.asked {
                c.destroy(asked);
            }
        }
    }

    /// The server has taken our copy or refused it, if this is what it answers. Only the window with the keyboard hears what is there now. The
    /// others hear it when they get the keyboard.
    pub(super) fn copy_decided(&mut self, c: &Connection, answer: Proxy, has_focus: bool) {
        if let Some(copy) = &mut self.copy
            && copy.asked == Some(answer)
        {
            copy.asked = None;
            copy.settled = has_focus;
            c.destroy(answer);
        }
    }

    /// Something is offered, of which more follows.
    pub(super) fn on_offer(&mut self, e: &Incoming) {
        self.offers.extend(e.object(0).map(|proxy| Offer {
            proxy,
            types: Vec::new(),
        }));
    }

    /// One more type of an offer.
    pub(super) fn on_type(&mut self, e: &Incoming) {
        if let Some(offer) = self.offers.iter_mut().find(|o| o.proxy == e.object)
            && offer.types.len() < 256
        {
            offer.types.extend(e.text(0).map(str::to_owned));
        }
    }

    /// This is there now.
    pub(super) fn on_selection(&mut self, c: &Connection, e: &Incoming) {
        let old = std::mem::replace(&mut self.selection, e.object(0));
        if old != self.selection {
            self.forget_offer(c, old);
        }
        if let Some(copy) = &mut self.copy {
            copy.settled = copy.asked.is_none();
        }
    }
}
