//! Where a program runs: in windows, in a terminal, without a display, or in a browser.

#[cfg(feature = "desktop")]
pub(crate) mod desktop;
#[cfg(feature = "headless")]
mod headless;
#[cfg(any(feature = "headless", feature = "embed"))]
mod key_names;
#[cfg(feature = "desktop")]
mod keys;
#[cfg(feature = "command-line")]
mod line;
#[cfg(any(feature = "desktop", feature = "headless", feature = "terminal"))]
mod places;
#[cfg(feature = "headless")]
mod png;
#[cfg(all(feature = "command-line", feature = "terminal"))]
mod prompt;
#[cfg(feature = "headless")]
mod script;
#[cfg(any(feature = "headless", feature = "embed", target_family = "wasm"))]
pub(crate) mod surface;
#[cfg(feature = "desktop")]
mod swipe;
#[cfg(feature = "terminal")]
mod terminal;
#[cfg(feature = "desktop")]
mod title;
#[cfg(target_family = "wasm")]
pub(crate) mod web;

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int};

#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "embed",
    target_family = "wasm"
))]
use mosaic_scene::Scene;

use mosaic_abi::Tap;

use crate::abi::{App, INTERFACE};
use crate::core::{mos_stack_ends, mos_start, share_text};
use crate::runtime::{self, Main, with};
use crate::services::{self, Wish};

/// The front that runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)] // Which there are depends on the features.
enum Front {
    None,
    Desktop,
    Terminal,
    Line,
    Headless,
    Web,
    /// Another program has it as a library.
    Library,
}

static FRONT: Main<Cell<Front>> = Main::new(Cell::new(Front::None));

/// Lines of the program, while it has the terminal.
static LINES: Main<RefCell<Vec<String>>> = Main::new(RefCell::new(Vec::new()));

/// Whether the program is drawn in a terminal.
pub(crate) fn is_terminal() -> bool {
    FRONT.get() == Front::Terminal
}

/// Whether windows are drawn in a terminal: also those of a program for the command line, which are only there now and then.
pub(crate) fn has_cells() -> bool {
    is_terminal() || is_line()
}

/// Whether the window is the program's own, and not a terminal or a view of another program.
pub(crate) fn has_own_window() -> bool {
    !has_cells() && FRONT.get() != Front::Library
}

/// Whether somebody here can say where the device is.
pub(crate) fn knows_place() -> bool {
    matches!(FRONT.get(), Front::Desktop | Front::Web)
}

/// Whether nobody is there: a script plays the person, or a test.
pub(crate) fn is_headless() -> bool {
    FRONT.get() == Front::Headless
}

/// Whether it is a program for the command line, which has no window.
pub(crate) fn is_line() -> bool {
    FRONT.get() == Front::Line
}

/// `haptics.tap`. Windows and pages do it at once, so that only programs that use it have the code.
pub(crate) fn tap(tap: Tap) {
    match FRONT.get() {
        #[cfg(feature = "desktop")]
        Front::Desktop => mosaic_shell::tap(tap),
        #[cfg(target_family = "wasm")]
        Front::Web => web::feel(tap),
        Front::Headless | Front::Library => services::wish(Wish::Tap(tap)),
        _ => {}
    }
}

/// Gives the terminal back before the program ends.
pub(crate) fn leave() {
    #[cfg(feature = "terminal")]
    if is_terminal() {
        FRONT.set(Front::None);
        terminal::leave();
        for line in LINES.take() {
            print(&line);
        }
    }
    #[cfg(feature = "command-line")]
    if is_line() {
        mosaic_tui::restore();
        line::release();
        line::flush();
    }
}

/// `print`
pub(crate) fn print(line: &str) {
    if is_terminal() {
        // It would be written over the picture.
        LINES.borrow_mut().push(line.to_owned());
        return;
    }
    #[cfg(feature = "command-line")]
    if is_line() {
        // What somebody prints to look for a mistake isn't a part of the output.
        line::put(&format!("{line}\n"), true);
        return;
    }
    #[cfg(not(any(target_family = "wasm", target_os = "android")))]
    {
        use std::io::Write;
        // Nobody may be there to read it.
        let _ = writeln!(std::io::stdout(), "{line}");
    }
    #[cfg(target_family = "wasm")]
    web::print(line);
    #[cfg(target_os = "android")]
    crate::services::android::log(line);
}

/// How the program was made: `mos_app.optimize`.
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "embed",
    target_family = "wasm"
))]
const MEMORY: u8 = 3;

/// A scene for a window that is painted with pixels.
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "embed",
    target_family = "wasm"
))]
pub(crate) fn new_scene() -> Scene {
    let mut fonts = if cfg!(feature = "bundled-fonts") || with(|rt| rt.fake.is_some()) {
        bundled_fonts()
    } else {
        mosaic_text::FontDb::system()
    };
    #[cfg(any(unix, windows))]
    fonts.set_loader(crate::fonts::load);
    #[cfg(target_family = "wasm")]
    fonts.set_painter(web::PAINTER);
    let (is_small, language) = with(|rt| (rt.app.optimize == MEMORY, rt.language.clone()));
    fonts.set_locale(&language);
    for font in own_fonts() {
        // What isn't a font was said when the program was built.
        _ = fonts.register(font.clone());
    }
    if is_small {
        // Enough for a few styles and a Latin script. More text is shaped again more often.
        fonts.set_word_cache(32 << 10);
    }
    Scene::new(fonts)
}

/// Measures texts while there is no window.
pub(crate) fn ruler() -> mosaic_scene::Ruler {
    #[cfg(any(feature = "desktop", feature = "headless", target_family = "wasm"))]
    if !has_cells() {
        return new_scene().ruler();
    }
    #[cfg(feature = "terminal")]
    let fonts = mosaic_text::FontDb::cells(mosaic_text::Cells {
        width: mosaic_tui::CELL_WIDTH,
        height: mosaic_tui::CELL_HEIGHT,
        joins: false,
    });
    #[cfg(not(feature = "terminal"))]
    let fonts = mosaic_text::FontDb::new();
    mosaic_scene::Scene::new(fonts).ruler()
}

/// The fonts of the package, which are beside the program. `mosaic build` writes the list.
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "embed",
    target_family = "wasm"
))]
fn own_fonts() -> &'static [mosaic_text::FontData] {
    static FONTS: std::sync::OnceLock<Vec<mosaic_text::FontData>> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let list = crate::services::files::read_asset("fonts/all.txt").unwrap_or_default();
        let list = String::from_utf8_lossy(&list);
        let read = |name| crate::services::files::read_asset(name).ok();
        list.lines().filter_map(read).map(Into::into).collect()
    })
}

/// The fonts that come with Mosaic, in the program or from the folder `MOSAIC_FONTS`.
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "embed",
    target_family = "wasm"
))]
fn bundled_fonts() -> mosaic_text::FontDb {
    #[cfg(feature = "bundled-fonts")]
    return mosaic_text::FontDb::bundled();
    #[cfg(not(feature = "bundled-fonts"))]
    {
        use mosaic_text::{FontDb, Generic};
        let Some(folder) = std::env::var_os("MOSAIC_FONTS") else {
            return FontDb::system();
        };
        let mut fonts = FontDb::new();
        fonts.add_directory(folder);
        for generic in Generic::ALL {
            let is_mono = generic == Generic::Mono;
            fonts.set_generic(generic, if is_mono { "JetBrains Mono" } else { "Inter" });
        }
        fonts
    }
}

/// Asks on another thread whether messages of the system may be shown.
#[cfg(any(feature = "desktop", feature = "terminal"))]
fn ask_to_notify(ticket: crate::ops::Ticket) {
    crate::ops::work("notifications", move || {
        let answer = crate::ops::Answer::Done(crate::services::tell::ask());
        crate::ops::arrive(crate::ops::Arrival::Answer(ticket, answer));
    });
}

/// Shows a message of the system on another thread, for programs in a terminal.
#[cfg(feature = "terminal")]
fn notify(ticket: crate::ops::Ticket, title: String, text: String) {
    // SAFETY: the program has a C string there.
    let app = with(|rt| unsafe { crate::abi::c_text(rt.app.title) });
    crate::ops::work("notifications", move || {
        let done = crate::services::tell::notify(app, &title, &text);
        let answer = crate::ops::Answer::Done(done);
        crate::ops::arrive(crate::ops::Arrival::Answer(ticket, answer));
    });
}

/// The title of the first window, until the program changes it.
#[cfg(any(feature = "terminal", target_family = "wasm"))]
fn title_of(app: &'static App) -> &'static str {
    match crate::turns::app_windows(app).first() {
        // SAFETY: it is a constant of the program.
        Some(window) if !window.title.is_null() => unsafe { crate::core::borrow(window.title) },
        // SAFETY: the program has a C string there.
        _ => unsafe { crate::abi::c_text(app.title) },
    }
}

/// Starts the program for a test, which opens the windows. The person speaks the language of the program.
#[cfg(feature = "test")]
pub(crate) fn begin_test(app: &'static App, language: String) {
    FRONT.set(Front::Headless);
    begin(app, language);
    with(|rt| rt.fake = Some(crate::services::clock::Fake::NEW));
}

#[cfg(feature = "embed")]
pub(crate) use key_names::key_called;

/// Starts the program for another one, which has it as a library. Without a language it is that of the system.
#[cfg(feature = "embed")]
pub(crate) fn begin_library(app: &'static App, language: Option<String>) {
    FRONT.set(Front::Library);
    #[cfg(feature = "desktop")]
    let language = language.or_else(mosaic_shell::language);
    let language = language.unwrap_or_else(|| "en".to_owned());
    begin(app, language);
    crate::ops::set_waker(crate::embed::wake);
}

/// Shows the windows of a library until all are closed.
#[cfg(all(feature = "embed", feature = "desktop"))]
pub(crate) fn run_library() -> c_int {
    let app = with(|rt| rt.app);
    let result = desktop::run_library(app);
    crate::ops::set_waker(crate::embed::wake);
    match result {
        Ok(()) => 0,
        Err(why) => {
            crate::stop::warn("platform.none", &why);
            1
        }
    }
}

/// Makes a PNG file.
#[cfg(feature = "test")]
pub(crate) fn encode(picture: &mosaic_paint::Pixmap) -> Vec<u8> {
    png::encode(picture)
}

/// Starts the program, before its first window opens.
fn begin(app: &'static App, language: String) {
    if app.interface != INTERFACE {
        crate::stop::stop(
            "runtime.interface",
            &format!(
                "the program was made for version {} of the library, and this is {INTERFACE}",
                app.interface
            ),
        );
    }
    share_text();
    // SAFETY: nothing of the program runs yet.
    unsafe { mos_stack_ends(crate::stop::stack_end()) };
    runtime::start(app);
    with(|rt| rt.language = language);
    // SAFETY: this is the first call.
    unsafe { mos_start(app) };
}

pub(crate) fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Runs the program: `main` returns what this does.
///
/// # Safety
/// `app` describes the program and stays as it is. Called once, by the main thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_main(
    app: *const App,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    // SAFETY: the caller promises it.
    let app: &'static App = unsafe { &*app };
    #[cfg(any(feature = "desktop", feature = "headless", feature = "terminal"))]
    // SAFETY: they come from `main`.
    unsafe {
        places::started_with(app, argc, argv);
    }
    #[cfg(not(any(feature = "desktop", feature = "headless", feature = "terminal")))]
    let _ = (argc, argv);
    // Nothing of the program is left when it is over.
    let code = run(app);
    crate::ops::finish_line();
    #[cfg(feature = "kernels")]
    crate::kernels::close();
    code
}

/// Runs a program for the command line: `main` returns what this does.
///
/// # Safety
/// As for [`mos_main`].
#[cfg(feature = "command-line")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_main_line(
    app: *const App,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    // SAFETY: the caller promises it.
    let (app, given): (&'static App, _) = unsafe { (&*app, line::given(argc, argv)) };
    FRONT.set(Front::Line);
    let code = line::run(app, given);
    crate::ops::finish_line();
    #[cfg(feature = "kernels")]
    crate::kernels::close();
    code
}

/// The command line, for the services.
#[cfg(feature = "command-line")]
pub(crate) use line::{can_show, chunk, finish, leave_prompt, put, screen, words};

/// Runs in the first place that is there. Later ones are for machines without the earlier ones.
fn run(app: &'static App) -> c_int {
    #[cfg(feature = "headless")]
    if let Some(wanted) = headless::wanted() {
        FRONT.set(Front::Headless);
        begin(app, "en-US".to_owned());
        return headless::run(wanted);
    }
    type Run = fn(&'static App) -> Result<(), String>;
    let fronts: &[(Front, &str, Run)] = &[
        #[cfg(feature = "desktop")]
        (Front::Desktop, "window", desktop::run),
        #[cfg(feature = "terminal")]
        (Front::Terminal, "terminal", terminal::run),
        #[cfg(target_family = "wasm")]
        (Front::Web, "web", web::run),
    ];
    let place = var("MOSAIC_RUN");
    let mut problem = "it was made without a place to run in".to_owned();
    for (front, name, run) in fronts {
        if place.as_deref().is_some_and(|place| place != *name) {
            continue;
        }
        FRONT.set(*front);
        let result = run(app);
        leave();
        let has_run = runtime::is_started();
        // On Android and the web, `run` only begins.
        if !cfg!(any(target_os = "android", target_family = "wasm")) {
            runtime::end();
        }
        match result {
            Ok(()) => return 0,
            Err(why) => problem = why,
        }
        if has_run {
            break;
        }
    }
    FRONT.set(Front::None);
    crate::stop::warn("platform.none", &problem);
    1
}
