//! What a program for phones and macOS has to say about itself.

use mosaic_base::{ASKS, Ask, Symbol};
use mosaic_bundle::JavaPart;
use mosaic_c::whole::{plays_from_elsewhere, plays_in_background};
use mosaic_check::Checked;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CompId, Const, Expr, ExprKind, FuncBody, FuncId, Optimize, PageFact, Program, ServiceId, TyId,
};

/// What a program has to say because something in it that isn't left out uses it.
#[derive(Clone, Default)]
pub struct Uses {
    /// It sends requests, has connections, or shows pictures or plays recordings that may be somewhere else, for which it has to have the permission.
    pub network: bool,
    /// It reads texts aloud.
    pub voices: bool,
    /// It puts pictures on the clipboard.
    pub pictures: bool,
    /// Its sound goes on while nobody looks at it.
    pub background: bool,
    /// What people are asked for before the program gets it.
    pub asks: Vec<&'static Ask>,
    /// What it needs in Java, for Android.
    pub java: Vec<JavaPart>,
}

/// How the functions begin that need something in Java. Requests are what needs the network.
const JAVA: [(&str, JavaPart); 7] = [
    ("camera.", JavaPart::Asking),
    ("location.", JavaPart::Location),
    ("microphone.", JavaPart::Asking),
    ("notifications.", JavaPart::Notifications),
    ("pad_port.", JavaPart::Gamepads),
    ("speech.", JavaPart::Speech),
    ("tape.show", JavaPart::Sound),
];

impl Uses {
    /// Looks at the whole program, as it is on the target. Of a library for other programs only these components are there, and not what our
    /// library exports to it.
    pub fn of(checked: &Checked, target: &str, exported: Option<&[CompId]>) -> Self {
        let is_library = exported.is_some();
        let roots = exported.unwrap_or_default().iter();
        let only = MonoOptions {
            target: Some(Symbol::new(target)),
            roots: roots.map(|id| checked.program.comps[*id].path).collect(),
            ..MonoOptions::app()
        };
        let mut uses = Self::default();
        let Ok(program) = mono_with(checked.program.clone(), &only) else {
            return uses;
        };
        uses.background = plays_in_background(&program);
        let mut has_addresses = false;
        let mut has_player = false;
        for func in program.funcs.iter() {
            if let FuncBody::Intrinsic(name) = func.body {
                let name = name.as_str();
                uses.network |= name.starts_with("http.") || name.starts_with("wire.");
                uses.voices |= name == "speech.utter";
                uses.pictures |= name == "clipboard.write_picture";
                has_addresses |= name == ADDRESS;
                has_player |= name == "tape.load" || name == "tape.begin";
                let java = JAVA.iter().find(|(start, _)| name.starts_with(start));
                if let Some((_, part)) = java
                    && !uses.java.contains(part)
                {
                    uses.java.push(*part);
                }
                let asked = ASKS.iter().find(|ask| ask.has(name));
                // Nobody tells a program in another one where the device is.
                let asked = asked.filter(|ask| !is_library || ask.service != "location");
                uses.asks.extend(asked);
            }
        }
        uses.asks.sort_by_key(|ask| ask.service);
        uses.asks.dedup();
        if !uses.asks.is_empty() {
            let called = services_called(program.clone());
            uses.asks.retain(|ask| {
                let service = program.library_service(ask.service);
                service.is_none_or(|(id, _)| called.contains(&id))
            });
        }
        // Only Android wants to know that.
        uses.network = uses.network
            || target == "android"
                && (has_player && plays_from_elsewhere(&program)
                    || has_addresses && loads_pictures(program));
        uses.java.extend(uses.network.then_some(JavaPart::Requests));
        uses
    }
}

/// The services that code uses. A component that consumes one has all of its functions in the program, also if it only calls them elsewhere.
fn services_called(mut program: Program) -> Vec<ServiceId> {
    struct Called(Vec<ServiceId>);
    impl Visitor for Called {
        fn service_id(&mut self, id: &ServiceId) {
            self.0.push(*id);
        }
    }
    for comp in &mut program.comps.raw {
        comp.consumes.clear();
        comp.implements = None;
    }
    for func in &mut program.funcs.raw {
        func.needs.clear();
    }
    let mut called = Called(Vec::new());
    read::walk_program(&mut called, &program);
    called.0
}

/// The function that makes a picture of an address. No view loads anything else by itself.
const ADDRESS: &str = "image.url";

/// Whether one of the pictures may come from the network: its address says so, or is only known when the program runs.
fn loads_pictures(mut program: Program) -> bool {
    // The picture for links to a page is only for pages.
    for comp in &mut program.comps.raw {
        comp.page.retain(|(fact, _)| *fact == PageFact::Title);
    }
    // Afterwards an address that is put together from constants is one constant.
    let program = opt(program, &OptOptions::release(Optimize::Balanced));
    let mut addresses = Addresses(&program, false);
    read::walk_program(&mut addresses, &program);
    addresses.1
}

struct Addresses<'a>(&'a Program, bool);

impl Addresses<'_> {
    fn makes_picture(&self, id: FuncId) -> bool {
        matches!(self.0.funcs[id].body, FuncBody::Intrinsic(name) if name.as_str() == ADDRESS)
    }
}

impl Visitor for Addresses<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Call(id, _, args) = &e.kind
            && let [only] = &args[..]
            && let ExprKind::Const(Const::Str(address)) = &only.kind
            && self.makes_picture(*id)
        {
            // As the program itself decides it. Others are data, or files of the program.
            let address = address.as_str();
            self.1 |= address.starts_with("https://") || address.starts_with("http://");
        } else {
            read::walk_expr(self, e);
        }
    }

    // Any other mention.
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.1 |= self.makes_picture(*id);
    }
}

#[cfg(test)]
mod tests {
    use mosaic_check::{Project, check, exports, reasons};

    use super::*;
    use crate::testing::TestFolder;
    use crate::workspace::Workspace;

    /// Whether a program asks for the network.
    fn asks(main: &str) -> bool {
        let folder = TestFolder::package(main);
        let workspace = Workspace::open(folder.path()).expect("a package");
        let checked = super::super::checked(&workspace);
        let checked = checked.unwrap_or_else(|wrong| panic!("{wrong:?}"));
        Uses::of(&checked, "android", None).network
    }

    #[test]
    fn requests_need_the_network() {
        assert!(asks(REQUEST));
    }

    #[test]
    fn sockets_need_the_network() {
        assert!(asks(SOCKET));
    }

    #[test]
    fn pictures_with_an_address_need_the_network() {
        assert!(asks(ADDRESSED));
    }

    #[test]
    fn pictures_whose_address_is_not_known_yet_need_the_network() {
        assert!(asks(TYPED));
    }

    #[test]
    fn recordings_with_an_address_need_the_network() {
        let plays = |media| PLAYS.replace("MEDIA", media);
        for service in ["player", "sounds"] {
            let one = |media| plays(media).replace("player", service);
            assert!(asks(&one("Media.url(\"https://example.com/a.mp3\")")));
            assert!(!asks(&one("Media.bytes([1, 2])")));
        }
    }

    #[test]
    fn a_program_that_loads_nothing_asks_for_nothing() {
        assert!(!asks("export component Home { \"Hello\" }\n"));
        assert!(!asks(OWN));
    }

    #[test]
    fn only_what_is_used_is_there_in_java() {
        let needs = |main: &str| {
            let checked = check(&Project::single("main.mos", main));
            let wrong: Vec<_> = checked.diagnostics.iter().map(|d| &d.message).collect();
            assert!(wrong.is_empty(), "{wrong:?}");
            Uses::of(&checked, "android", None).java
        };
        let after_press = |module: &str, service: &str, code: &str| {
            let import = format!("import std.{module}.{{{service}}}\n");
            let import = if module.is_empty() { "" } else { &import };
            needs(&format!(
                "{import}import std.ui.{{Button}}\n\ncomponent Home {{\n  consume {service}\n  Button(\"Do it\", on click => {{ {code} }})\n}}\n\n\
                 app Plain {{\n  location_reason = \"To show it.\"\n  window Main {{ Home() }}\n}}\n"
            ))
        };
        assert!(needs("app Plain { window Main { \"Hello\" } }\n").is_empty());
        let asks = "let _ = await location.now()";
        let found = after_press("location", "location", asks);
        assert_eq!(found, [JavaPart::Location]);
        let found = after_press("gamepad", "gamepad", "gamepad.rumble()");
        assert_eq!(found, [JavaPart::Gamepads]);
        let found = after_press("speech", "speech", "let _ = await speech.say(\"a\")");
        assert_eq!(found, [JavaPart::Speech]);
        let shows = "let _ = await notifications.show(\"a\")";
        let found = after_press("", "notifications", shows);
        assert_eq!(found, [JavaPart::Notifications]);
        let records = "let _ = await microphone.record()";
        let found = after_press("media", "microphone", records);
        assert!(found.contains(&JavaPart::Asking), "{found:?}");
        let found = needs(
            "import std.media.{Media, player}\nimport std.ui.{Button}\n\ncomponent Home {\n  consume player\n  \
             Button(\"Play\", on click => player.play(Media(\"https://example.com/a.mp3\", title: \"A\")))\n}\n\napp Plain { window Main { Home() } }\n",
        );
        assert!(found.contains(&JavaPart::Sound), "{found:?}");
        let found = after_press("media", "camera", "let _ = await camera.photo()");
        assert_eq!(found, [JavaPart::Asking]);
        let gets = "let _ = await http.get(\"https://example.com\")";
        assert_eq!(after_press("", "http", gets), [JavaPart::Requests]);
        let taps = after_press("haptics", "haptics", "haptics.tap(.impact)");
        assert!(taps.is_empty());
    }

    #[test]
    fn the_picture_for_links_to_a_page_is_not_loaded() {
        assert!(!asks(PAGE));
    }

    /// What a program doesn't say.
    fn unsaid(text: &str, target: &str) -> Vec<String> {
        let project = Project::single("main.mos", text);
        let checked = check(&project);
        let wrong: Vec<_> = checked.diagnostics.iter().map(|d| &d.message).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        let asks = Uses::of(&checked, target, None).asks;
        let found = reasons(&project, &checked.program, target, &asks);
        found.into_iter().map(|d| d.message).collect()
    }

    #[test]
    fn only_who_asks_needs_a_reason() {
        let message = ["`Around` uses `location`, and doesn't say why"];
        assert_eq!(unsaid(WHERE, "ios"), message);
        assert_eq!(unsaid(WHERE, "macos"), message);
        // It only asks elsewhere.
        assert!(unsaid(WHERE, "android").is_empty());
        let said = WHERE.replace(
            "app Around {",
            "app Around {\n  location_reason = \"To show how exact it is.\"",
        );
        assert!(unsaid(&said, "ios").is_empty());
    }

    #[test]
    fn who_sees_needs_a_reason() {
        for target in ["ios", "macos", "android"] {
            let message = ["`Around` uses `camera`, and doesn't say why"];
            assert_eq!(unsaid(SEES, target), message, "{target}");
        }
        let said = SEES.replace(
            "app Around {",
            "app Around {\n  camera_reason = \"To read the code on a ticket.\"",
        );
        assert!(unsaid(&said, "ios").is_empty());
        // A video is no camera.
        let video = SEES.replace(
            "CameraView(",
            "Video(Media.url(\"https://example.com/a.mp4\"), captions: none, ",
        );
        let video = video.replace("CameraView", "Media, Video");
        assert!(unsaid(&video, "ios").is_empty());
    }

    #[test]
    fn a_library_finds_no_place() {
        let services = |text: &str| -> Vec<_> {
            let project = Project::single("main.mos", text);
            let checked = check(&project);
            let found = exports(&project, &checked).components;
            assert_eq!(found.len(), 1);
            let asks = Uses::of(&checked, "ios", Some(&found)).asks;
            asks.into_iter().map(|ask| ask.service).collect()
        };
        assert!(services(WHERE).is_empty());
        let sees = SEES.replace("app Around {", "export component Eye {");
        let sees = sees.replace(
            "window Main { CameraView(label: \"What the camera sees\") }",
            "CameraView(label: \"\")",
        );
        assert_eq!(services(&sees), ["camera"]);
    }

    const WHERE: &str = r#"import std.location.{location}

export component Here {
  consume location, system
  state note = ""
  Text(note)
  mount {
    if system.platform() != "android" {
      note = if let .ok(place) = await location.now() { "Within ${place.accuracy} m" } else { "?" }
    }
  }
}

app Around {
  window Main { Here() }
}
"#;

    const SEES: &str = r#"import std.media.{CameraView}

app Around {
  window Main { CameraView(label: "What the camera sees") }
}
"#;

    const REQUEST: &str = r#"export component Home {
  consume http
  state text = ""
  mount {
    if let .ok(answer) = await http.get("https://example.com/a.txt") { text = "${answer.status}" }
  }
  Text(text)
}
"#;

    const SOCKET: &str = r#"import std.sockets.{Socket, socket}

export component Home {
  provide socket = Socket("wss://example.com/rooms/5") { Room() }
}

component Room {
  consume socket
  if socket.connected { "Here" } else { "Away" }
}
"#;

    const PLAYS: &str = r#"import std.media.{Media, player}

export component Home {
  consume player
  Button("Listen", on click => player.play(MEDIA))
}
import std.ui.{Button}
"#;

    const ADDRESSED: &str = r#"const site = "https://example.com"

export component Home { Image(image.url("$site/cover.png"), label: "A desert") }
"#;

    const TYPED: &str = r#"import std.ui.{TextField}

export component Home {
  state address = ""
  Column {
    TextField("Address", value: bind address)
    Image(image.url(address), label: "What is there")
  }
}
"#;

    const OWN: &str = r#"const drawing = "%3Csvg xmlns='http://www.w3.org/2000/svg' width='8' height='8'/%3E"

export component Home {
  Column {
    Image(image.url("data:image/svg+xml,$drawing"), label: "Nothing")
    Image(image.pixels([255, 0, 0, 255], width: 1), label: "Red")
  }
}
"#;

    const PAGE: &str = r#"export component Home {
  page(title: "Cakes", picture: image.url("https://example.com/cake.jpg"))
  Text("Cakes")
}
"#;
}
