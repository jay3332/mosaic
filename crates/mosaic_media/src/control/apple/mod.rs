//! `MPNowPlayingInfoCenter` and `MPRemoteCommandCenter`: the lock screen, the menu bar of a Mac, and all buttons.

#[cfg(target_os = "ios")]
pub(crate) mod session;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send, msg_send_id};
use objc2_foundation::{NSData, NSMutableDictionary, NSNumber, NSSize, NSString};
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::Duration;

use super::{Ask, Changed, Panel, Shown, Wish};

#[link(name = "MediaPlayer", kind = "framework")]
unsafe extern "C" {
    static MPMediaItemPropertyTitle: &'static NSString;
    static MPMediaItemPropertyArtist: &'static NSString;
    static MPMediaItemPropertyAlbumTitle: &'static NSString;
    static MPMediaItemPropertyArtwork: &'static NSString;
    static MPMediaItemPropertyPlaybackDuration: &'static NSString;
    static MPNowPlayingInfoPropertyElapsedPlaybackTime: &'static NSString;
    static MPNowPlayingInfoPropertyPlaybackRate: &'static NSString;
    static MPNowPlayingInfoPropertyDefaultPlaybackRate: &'static NSString;
}

/// How it plays.
const PLAYING: usize = 1;
const PAUSED: usize = 2;
const STOPPED: usize = 3;
/// What a command answers.
const DONE: isize = 0;

/// A command and what is called for it.
struct Command {
    command: Retained<AnyObject>,
    target: Retained<AnyObject>,
}

impl Command {
    /// `name` is the property of the command center.
    fn new(name: Named, wish: impl Fn(&AnyObject) -> Wish + 'static, ask: &Ask) -> Option<Self> {
        let ask = Arc::clone(ask);
        let handler = RcBlock::new(move |event: NonNull<AnyObject>| -> isize {
            // SAFETY: the system gives an event that lives as long as the call.
            ask(wish(unsafe { event.as_ref() }));
            DONE
        });
        // SAFETY: these are the documented types. The command keeps a copy of the block.
        unsafe {
            let center: Option<Retained<AnyObject>> =
                msg_send_id![class!(MPRemoteCommandCenter), sharedCommandCenter];
            let command = name(&*center?)?;
            let target: Option<Retained<AnyObject>> =
                msg_send_id![&command, addTargetWithHandler: &*handler];
            Some(Self {
                command,
                target: target?,
            })
        }
    }

    fn set_enabled(&self, on: bool) {
        // SAFETY: this is the documented type.
        unsafe { msg_send![&self.command, setEnabled: Bool::new(on)] }
    }
}

impl Drop for Command {
    fn drop(&mut self) {
        self.set_enabled(false);
        // SAFETY: this is what was given for the block.
        unsafe { msg_send![&self.command, removeTarget: &*self.target] }
    }
}

/// Gives a command of the center.
type Named = unsafe fn(&AnyObject) -> Option<Retained<AnyObject>>;

/// A function that asks the center for one of its commands.
macro_rules! named {
    ($name:ident) => {{
        /// # Safety
        /// The object must be the command center.
        unsafe fn command(center: &AnyObject) -> Option<Retained<AnyObject>> {
            // SAFETY: the center has this property, and it is an object.
            unsafe { msg_send_id![center, $name] }
        }
        command
    }};
}

pub(super) struct NowPlaying {
    ask: Ask,
    /// Only while something is shown: another program could have the buttons otherwise.
    commands: Option<Commands>,
    cover: Option<Retained<AnyObject>>,
    #[cfg(target_os = "ios")]
    interruptions: Option<session::Interruptions>,
}

struct Commands {
    /// Play, pause, both, and stop.
    always: Vec<Command>,
    next: Option<Command>,
    previous: Option<Command>,
    place: Option<Command>,
}

impl Commands {
    fn new(ask: &Ask) -> Self {
        let simple = |name, wish| Command::new(name, move |_| wish, ask);
        let always = [
            simple(named!(playCommand), Wish::Resume),
            simple(named!(pauseCommand), Wish::Pause),
            simple(named!(togglePlayPauseCommand), Wish::Toggle),
            simple(named!(stopCommand), Wish::Stop),
        ];
        let place = |event: &AnyObject| {
            // SAFETY: this command only sends events that have this property.
            let to: f64 = unsafe { msg_send![event, positionTime] };
            Wish::Seek(Duration::try_from_secs_f64(to).unwrap_or_default())
        };
        Self {
            always: always.into_iter().flatten().collect(),
            next: simple(named!(nextTrackCommand), Wish::Next),
            previous: simple(named!(previousTrackCommand), Wish::Previous),
            place: Command::new(named!(changePlaybackPositionCommand), place, ask),
        }
    }

    fn enable(&self, shown: &Shown) {
        for command in &self.always {
            command.set_enabled(true);
        }
        for (command, on) in [
            (&self.next, shown.has_next),
            (&self.previous, shown.has_previous),
            (&self.place, shown.length.is_some()),
        ] {
            if let Some(command) = command {
                command.set_enabled(on);
            }
        }
    }
}

impl NowPlaying {
    pub fn new(ask: Ask) -> Self {
        Self {
            #[cfg(target_os = "ios")]
            interruptions: None,
            ask,
            commands: None,
            cover: None,
        }
    }
}

fn center() -> Option<Retained<AnyObject>> {
    // SAFETY: the class has this, and it is an object.
    unsafe { msg_send_id![class!(MPNowPlayingInfoCenter), defaultCenter] }
}

/// A picture as the system wants it.
fn artwork(bytes: &[u8]) -> Option<Retained<AnyObject>> {
    let name = if cfg!(target_os = "macos") {
        c"NSImage"
    } else {
        c"UIImage"
    };
    let class = AnyClass::get(name.to_str().ok()?)?;
    let data = NSData::with_bytes(bytes);
    // SAFETY: these are the documented types. Data that isn't a picture gives nothing.
    unsafe {
        let image: Option<Retained<AnyObject>> =
            msg_send_id![msg_send_id![class, alloc], initWithData: &*data];
        let image = image?;
        let size: NSSize = msg_send![&image, size];
        let give = RcBlock::new(move |_: NSSize| -> NonNull<AnyObject> {
            // Whoever asks doesn't own it, and it lives as long as this block.
            NonNull::from(&*image)
        });
        let artwork = msg_send_id![class!(MPMediaItemArtwork), alloc];
        msg_send_id![artwork, initWithBoundsSize: size, requestHandler: &*give]
    }
}

impl Panel for NowPlaying {
    fn show(&mut self, shown: &Shown, changed: Changed) {
        #[cfg(target_os = "ios")]
        {
            if shown.is_running {
                session::take();
            }
            self.interruptions
                .get_or_insert_with(|| session::Interruptions::new(&self.ask));
        }
        self.commands
            .get_or_insert_with(|| Commands::new(&self.ask))
            .enable(shown);
        if changed.cover {
            self.cover = shown.cover.as_deref().and_then(artwork);
        }
        let mut info: Retained<NSMutableDictionary<NSString, AnyObject>> =
            NSMutableDictionary::new();
        let mut set = |name: &NSString, value: &AnyObject| {
            // SAFETY: both are objects, and names can be copied.
            unsafe {
                let _: () = msg_send![&mut *info, setObject: value, forKey: name];
            }
        };
        let number = NSNumber::new_f64;
        // SAFETY: the framework is linked, and these are texts that live as long as the program.
        unsafe {
            for (name, text) in [
                (MPMediaItemPropertyTitle, &shown.title),
                (MPMediaItemPropertyArtist, &shown.by),
                (MPMediaItemPropertyAlbumTitle, &shown.album),
            ] {
                if !text.is_empty() {
                    set(name, &NSString::from_str(text));
                }
            }
            if let Some(length) = shown.length {
                let length = number(length.as_secs_f64());
                set(MPMediaItemPropertyPlaybackDuration, &length);
            }
            if let Some(cover) = &self.cover {
                set(MPMediaItemPropertyArtwork, cover);
            }
            let position = number(shown.position.as_secs_f64());
            set(MPNowPlayingInfoPropertyElapsedPlaybackTime, &position);
            let speed = if shown.is_running { shown.speed } else { 0.0 };
            set(MPNowPlayingInfoPropertyPlaybackRate, &number(speed));
            set(MPNowPlayingInfoPropertyDefaultPlaybackRate, &number(1.0));
        }
        let Some(center) = center() else {
            return;
        };
        let state = if shown.is_running { PLAYING } else { PAUSED };
        // SAFETY: these are the documented types.
        unsafe {
            let _: () = msg_send![&center, setNowPlayingInfo: &*info];
            let _: () = msg_send![&center, setPlaybackState: state];
        }
    }

    fn hide(&mut self) {
        self.commands = None;
        self.cover = None;
        if let Some(center) = center() {
            // SAFETY: these are the documented types, and nothing is an allowed value.
            unsafe {
                let nothing: Option<&AnyObject> = None;
                let _: () = msg_send![&center, setNowPlayingInfo: nothing];
                let _: () = msg_send![&center, setPlaybackState: STOPPED];
            }
        }
        #[cfg(target_os = "ios")]
        {
            self.interruptions = None;
            session::give_back();
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    use super::*;

    /// There is one center for the whole process.
    static CENTER: Mutex<()> = Mutex::new(());

    /// Does what the system does when somebody presses a button, without telling other programs. Whether that was possible.
    fn press(command: &Command, place: Option<f64>) -> bool {
        // SAFETY: these are the types that the runtime says, and nothing is called that this system doesn't have.
        unsafe {
            let command = &*command.command;
            let is_on: Bool = msg_send![command, isEnabled];
            assert!(is_on.as_bool());
            for selector in [
                objc2::sel!(newCommandEvent),
                objc2::sel!(invokeCommandWithEvent:completion:),
            ] {
                let is_there: Bool = msg_send![command, respondsToSelector: selector];
                if !is_there.as_bool() {
                    println!("this system has no {selector:?}");
                    return false;
                }
            }
            let event: Retained<AnyObject> = match place {
                Some(place) => msg_send_id![command, newCommandEventWithPositionTime: place],
                None => msg_send_id![command, newCommandEvent],
            };
            let done = RcBlock::new(|_: *mut AnyObject| {});
            let _: () = msg_send![command, invokeCommandWithEvent: &*event, completion: &*done];
        }
        true
    }

    #[test]
    fn every_button_asks_for_what_it_says() {
        let _lock = CENTER.lock();
        let (sender, wishes) = channel();
        let ask: Ask = Arc::new(move |wish| {
            let _ = sender.send(wish);
        });
        let commands = Commands::new(&ask);
        commands.enable(&Shown {
            length: Some(Duration::from_secs(100)),
            has_next: true,
            has_previous: true,
            ..Shown::default()
        });
        assert_eq!(commands.always.len(), 4);
        let buttons =
            commands
                .always
                .iter()
                .zip([Wish::Resume, Wish::Pause, Wish::Toggle, Wish::Stop]);
        let others = [
            (&commands.next, None, Wish::Next),
            (&commands.previous, None, Wish::Previous),
            (
                &commands.place,
                Some(12.5),
                Wish::Seek(Duration::from_millis(12_500)),
            ),
            (&commands.place, Some(-1.0), Wish::Seek(Duration::ZERO)),
        ];
        let others = others
            .iter()
            .map(|(command, place, wish)| (command.as_ref().expect("it is there"), *place, *wish));
        for (command, place, wish) in buttons.map(|(c, w)| (c, None, w)).chain(others) {
            if !press(command, place) {
                return;
            }
            let heard = wishes.recv_timeout(Duration::from_secs(5));
            assert_eq!(heard, Ok(wish));
        }
        commands.enable(&Shown::default());
        for command in [&commands.next, &commands.previous, &commands.place] {
            let command = &*command.as_ref().expect("it is there").command;
            // SAFETY: this is the documented type.
            let is_on: Bool = unsafe { msg_send![command, isEnabled] };
            assert!(!is_on.as_bool());
        }
    }

    /// What is shown, as the system describes it, and whether it plays.
    fn seen() -> (Option<String>, usize) {
        // SAFETY: these are the documented types.
        unsafe {
            let center = center().expect("it is there");
            let info: Option<Retained<AnyObject>> = msg_send_id![&center, nowPlayingInfo];
            let info = info.map(|info| {
                let text: Retained<NSString> = msg_send_id![&info, description];
                text.to_string()
            });
            (info, msg_send![&center, playbackState])
        }
    }

    #[test]
    fn what_plays_is_shown_and_goes_away() {
        /// A blue pixel.
        const PIXEL: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90wS\xde\0\0\0\x0cIDATx\x9cc\xd0\xa88\x01\0\x024\x01i\x18F%\x0f\0\0\0\0IEND\xaeB`\x82";
        let _lock = CENTER.lock();
        let mut panel = NowPlaying::new(Arc::new(|_| {}));
        let all = Changed {
            text: true,
            cover: true,
            place: true,
        };
        let mut shown = Shown {
            title: "Coin".to_owned(),
            cover: Some(PIXEL.into()),
            length: Some(Duration::from_secs(100)),
            is_running: true,
            ..Shown::default()
        };
        panel.show(&shown, all);
        let (info, state) = seen();
        let info = info.expect("something is shown");
        for part in ["title = Coin", "playbackDuration = 100", "artwork = "] {
            assert!(info.contains(part), "{part} in {info}");
        }
        assert!(!info.contains("artist"));
        assert_eq!(state, PLAYING);
        // The system asks for the picture on its own threads.
        let cover = panel.cover.clone().expect("it is a picture");
        // SAFETY: this is the documented type.
        let image: Option<Retained<AnyObject>> =
            unsafe { msg_send_id![&cover, imageWithSize: NSSize::new(1.0, 1.0)] };
        assert!(image.is_some());

        shown.is_running = false;
        shown.cover = Some(b"no picture"[..].into());
        panel.show(&shown, all);
        let (info, state) = seen();
        assert!(!info.expect("something is shown").contains("artwork"));
        assert_eq!(state, PAUSED);
        panel.hide();
        assert_eq!(seen(), (None, STOPPED));
    }
}
