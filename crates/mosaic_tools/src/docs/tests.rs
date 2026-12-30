use mosaic_base::json::Json;

use super::*;
use crate::answer::{Answer, Exit};
use crate::style::Style;
use crate::testing::TestFolder;

fn text(library: &Library, question: &str) -> String {
    library.answer(question).unwrap().text(Style::default())
}

/// The names of what a question finds.
fn names(library: &Library, question: &str) -> Vec<String> {
    let docs = library.answer(question).unwrap();
    docs.topics()
        .iter()
        .map(|topic| library.name(*topic))
        .collect()
}

#[test]
fn everything_with_other_words_exists() {
    assert!(
        words::WORDS.is_sorted(),
        "`WORDS` is searched by halves, so it has to be sorted"
    );
    for (name, others) in words::WORDS {
        let is_word = |word: &str| word.chars().all(|c| c.is_lowercase() || c.is_numeric());
        assert!(
            others.split(' ').all(is_word),
            "{name}: `useState` is `usestate` in `WORDS`, and `v-if` is `vif`"
        );
    }
    let project = Project::new();
    let library = Library::new(&project);
    for (name, _) in words::WORDS {
        assert!(
            !library.named(name).is_empty(),
            "neither the language nor its library has `{name}` any more, so take it out of `src/docs/words.rs`"
        );
    }
}

/// What people ask, in the words of other toolkits and in plain ones. The answer has to be among the first three.
#[test]
fn questions_find_what_they_mean() {
    let project = Project::new();
    let library = Library::new(&project);
    let mut wrong = Vec::new();
    for (question, expected) in [
        ("modal", "Dialog"),
        ("popup window", "Dialog"),
        ("confirm delete", "Dialog"),
        ("beforeunload", "UnsavedChanges"),
        ("dropdown", "Select"),
        ("dropdown menu", "Menu"),
        ("pick a date", "DateField"),
        ("date picker", "DateField"),
        ("toggle", "Switch"),
        ("text input", "TextField"),
        ("multiline text", "TextArea"),
        ("loading spinner", "Spinner"),
        ("snackbar", "toasts"),
        ("autocomplete", "Combobox"),
        ("tag input", "ChipField"),
        ("date range", "DateRangeField"),
        ("submenu", "Submenu"),
        ("passthrough", "Rest"),
        ("color picker", "ColorField"),
        ("slideshow", "Carousel"),
        ("dismissible", "SwipeRow"),
        ("hstack", "Row"),
        ("vertical stack", "Column"),
        ("accordion", "Disclosure"),
        ("line chart", "Chart"),
        ("pie chart", "Donut"),
        ("sort a list", "List.sorted"),
        ("wait a second", "clock.sleep"),
        ("websocket", "Socket"),
        ("geolocation", "location"),
        ("gps", "location"),
        ("watchPosition", "location.follow"),
        ("read a file", "files.read"),
        ("fetch", "http"),
        ("copy to the clipboard", "clipboard"),
        ("parse json", "json.decode"),
        ("embed a file", "asset.text"),
        ("list the files of a folder", "asset.names"),
        ("blog posts with frontmatter", "markdown.files"),
        ("random number", "random"),
        ("upload", "DropZone"),
        ("drawer", "Sheet"),
        ("wizard", "Steps"),
        ("resizable panels", "SplitPane"),
        ("SplitView", "SplitPane"),
        ("two panes", "SplitPane"),
        ("write money", "int.money"),
        ("midnight", "Date.start"),
        ("diff of two texts", "TextChange.between"),
        ("favicon", "app"),
        ("stay at the end", "Scroll.stick_to_end"),
        ("scroll to the bottom", "Scroll.stick_to_end"),
        ("cancel a request", "async"),
        ("refinement type", "type"),
        ("file tree", "Tree"),
        ("keyboard shortcut", "Keys"),
        ("infinite scroll lazy", "Column.lazy"),
        ("accent color", "color.accent"),
        ("relative time", "ago"),
        ("save settings", "storage"),
        ("buttn", "Button"),
        ("star rating", "Rating"),
        ("quick open", "CommandPalette"),
        ("progress bar", "Progress"),
        ("error message", "ErrorNote"),
        ("fade in", "Transition.fade"),
        ("bouncy animation", "spring"),
        ("time picker", "TimeField"),
        ("loop", "for"),
        ("switch statement", "match"),
        ("closure", "lambda"),
        ("null", "none"),
        ("custom drawing", "draw"),
        ("cleanup", "defer"),
        ("percentage", "Ratio"),
        ("serializable", "Codable"),
        // Layout and looks
        ("center a div", "Box"),
        ("center text", "View.text_align"),
        ("absolute position", "View.align_self"),
        ("flexbox", "Row"),
        ("two columns", "Grid.columns"),
        ("equal width columns", "Grid"),
        ("space between items", "Row.gap"),
        ("full width", "View.width"),
        ("100vh", "View.height"),
        ("sticky header", "View.sticky"),
        ("media query", "self.width"),
        ("responsive layout", "self.width"),
        ("infinite scroll", "Column.lazy"),
        ("virtualized list", "Column.lazy"),
        ("dark mode", "look.dark"),
        ("rounded corners", "View.radius"),
        ("drop shadow", "View.shadow"),
        ("gradient background", "gradient"),
        ("hover effect", "when"),
        ("fade out", "Transition.fade"),
        ("spring animation", "spring"),
        ("bold text", "Font.bold"),
        ("rich text", "Span"),
        ("truncate text", "Text.overflow"),
        ("line clamp", "Text.max_lines"),
        ("letter spacing", "Font"),
        ("vertical align", "Row.align"),
        ("position fixed", "Layer"),
        ("overflow hidden", "View.clip"),
        ("window size", "self.width"),
        ("css variables", "theme"),
        ("rtl", "TextDirection"),
        ("3d", "Scene3D"),
        ("rotating cube", "Mesh"),
        ("shiny material", "Material"),
        // What people see and do
        ("toast", "toasts"),
        ("tooltip", "Tooltip"),
        ("bottom sheet", "Sheet"),
        ("sidebar", "SidebarLayout"),
        ("navbar", "Bar"),
        ("tab bar", "Tabs"),
        ("tab view", "Tabs"),
        ("skeleton loading", "Skeleton"),
        ("table with sorting", "Table"),
        ("svg icon", "Icon"),
        ("icon button", "IconButton"),
        ("choose an icon", "IconData"),
        ("list of all icons", "IconData"),
        ("radio buttons", "RadioGroup"),
        ("toggle switch", "Switch"),
        ("disable a button", "View.disabled"),
        ("number input", "NumberField"),
        ("price input", "AmountField"),
        ("otp input", "CodeField"),
        ("field for a price", "AmountField"),
        ("password field", "TextField"),
        ("search with suggestions", "Combobox"),
        ("form validation", "Field"),
        ("focus an input", "focus"),
        ("focus trap", "Layer.modal"),
        ("tab order", "View.tab_index"),
        ("hotkey", "Key.shortcut"),
        ("close on escape", "Layer.dismiss"),
        ("click outside", "Layer.dismiss"),
        ("right click", "Menu"),
        ("swipe to delete", "SwipeRow"),
        ("pull to refresh", "PullToRefresh"),
        ("refreshindicator", "PullToRefresh"),
        ("drag and drop", "DropZone"),
        ("upload a file", "DropZone"),
        ("download a file", "files.save_as"),
        ("screen reader", "View.label"),
        ("aria-label", "View.label"),
        ("aria-live", "View.live"),
        // How a program works
        ("debounce", "watch"),
        ("timer", "clock"),
        ("countdown", "clock"),
        ("fetch json", "json.decode"),
        ("post request", "http"),
        ("loading state", "Load"),
        ("error boundary", "ErrorNote"),
        ("local storage", "storage"),
        ("global state", "service"),
        ("conditional rendering", "if"),
        ("list rendering", "for"),
        ("route parameters", "app"),
        ("navigate to a page", "router"),
        ("go back", "router.back"),
        ("redirect", "router.replace"),
        ("open a link in a new tab", "window.open_url"),
        ("vibrate", "haptics.tap"),
        ("joystick", "gamepad"),
        ("keychain", "secrets"),
        ("text to speech", "speech.say"),
        ("aria-live", "window.announce"),
        ("fullscreen", "window.set_full_screen"),
        ("wake lock", "window.keep_awake"),
        ("notification permission", "notifications.request"),
        ("notification with buttons", "notifications.ask"),
        ("plan a message", "notifications.schedule"),
        ("show later", "notifications.schedule"),
        ("reminder", "notifications.schedule"),
        ("alarm", "notifications.schedule"),
        ("unit test", "test"),
        ("mock fetch", "test"),
        ("snapshot test", "TestView.matches_picture"),
        ("console log", "log"),
        // Values
        ("try catch", "Result"),
        ("throw error", "Result"),
        ("null check", "optional"),
        ("generics", "trait"),
        ("interface", "trait"),
        ("deep copy", "let"),
        ("merge two objects", ".with"),
        ("string interpolation", "string"),
        ("split a string", "string.split"),
        ("string length", "string.count"),
        ("uppercase", "string.upper"),
        ("regular expression", "Regex"),
        ("round a number", "float.round"),
        ("parse int", "int.parse"),
        ("format currency", "float.money"),
        ("format number", "float.text"),
        ("format a date", "Date.text"),
        ("current date", "Date.at"),
        ("date difference", "Date.days_since"),
        ("time zone", "clock.utc_offset"),
        ("uuid", "random"),
        ("filter a list", "List.filter"),
        ("sort an array", "List.sorted"),
        ("array length", "List.count"),
        ("group by", "List.grouped"),
        ("sort descending", "List.reversed"),
        ("sort backwards", "List.reversed"),
        ("plural", "Words"),
        ("plural forms", "Words"),
        ("translate a text", "Words"),
    ] {
        let found = names(&library, question);
        if !found.iter().take(3).any(|name| name == expected) {
            wrong.push(format!(
                "{question:?} should find {expected}, but finds {found:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The names used most in other toolkits and in CSS, as they are written there. Where there is one place to go, it comes
/// first. Where there are several, all of them are among the first three.
const NAMES_FROM_ELSEWHERE: &[(&str, &[&str])] = &[
    // React
    ("useState", &["state"]),
    ("useEffect", &["watch", "mount", "async computed"]),
    ("useMemo", &["computed"]),
    ("useCallback", &["func"]),
    ("useRef", &["state", "focus"]),
    ("useContext", &["context"]),
    ("createContext", &["context"]),
    ("useReducer", &["state"]),
    ("memo", &["computed"]),
    ("className", &["View", "template"]),
    ("onClick", &["on"]),
    ("onChange", &["on", "bind", "watch"]),
    ("children", &["children"]),
    ("key", &["for"]),
    ("Suspense", &["async computed"]),
    ("ErrorBoundary", &["Result", "ErrorNote"]),
    ("createPortal", &["Layer"]),
    ("Fragment", &["component"]),
    ("useNavigate", &["router"]),
    ("Redux", &["service"]),
    ("AnimatePresence", &["View.enter", "View.exit"]),
    // SwiftUI
    ("@State", &["state"]),
    ("@Binding", &["bind"]),
    ("@Observable", &["service", "state"]),
    ("@StateObject", &["service"]),
    ("@EnvironmentObject", &["service"]),
    ("@Environment", &["context"]),
    ("@AppStorage", &["storage"]),
    ("@FocusState", &["focus"]),
    ("@ViewBuilder", &["children"]),
    ("VStack", &["Column"]),
    ("HStack", &["Row"]),
    ("ZStack", &["Box"]),
    ("LazyVStack", &["Column"]),
    ("LazyVGrid", &["Grid"]),
    ("ForEach", &["for"]),
    ("List", &["List", "RowList"]),
    ("NavigationStack", &["app", "router"]),
    ("NavigationLink", &["Link"]),
    ("GeometryReader", &["self.width"]),
    ("Toggle", &["Switch", "Checkbox"]),
    ("IconPicker", &["IconData"]),
    ("Picker", &["Select", "DateField"]),
    ("Stepper", &["NumberField", "Steps"]),
    ("ScrollView", &["Scroll"]),
    (".frame", &["View.width"]),
    (".task", &["async computed", "mount"]),
    ("onAppear", &["mount"]),
    ("withAnimation", &["View.animate"]),
    ("matchedGeometryEffect", &["View.shared"]),
    ("ViewModifier", &["template"]),
    ("AsyncImage", &["Image"]),
    ("ProgressView", &["Progress", "Spinner"]),
    ("UIViewRepresentable", &["platform"]),
    // Flutter
    ("StatelessWidget", &["component"]),
    ("StatefulWidget", &["component"]),
    ("setState", &["state"]),
    ("initState", &["mount"]),
    ("dispose", &["defer"]),
    ("BuildContext", &["context"]),
    ("Container", &["Box", "Card"]),
    ("Stack", &["Box", "Column"]),
    ("Expanded", &["View.fill"]),
    ("SizedBox", &["View.width", "Row.gap"]),
    ("Padding", &["View.pad"]),
    ("Center", &["Box.align"]),
    ("Scaffold", &["Page", "SidebarLayout"]),
    ("AppBar", &["Bar", "SidebarLayout"]),
    ("ListView", &["Column", "RowList"]),
    ("ListView.builder", &["Column"]),
    ("GestureDetector", &["gesture"]),
    ("ElevatedButton", &["Button"]),
    ("MediaQuery", &["self.width"]),
    ("LayoutBuilder", &["self.width"]),
    ("FutureBuilder", &["async computed"]),
    ("InheritedWidget", &["context"]),
    ("Navigator", &["router"]),
    ("ThemeData", &["theme"]),
    ("AnimatedContainer", &["View.animate"]),
    ("Hero", &["View.shared"]),
    ("CustomPaint", &["draw"]),
    ("SnackBar", &["toasts", "Toasts"]),
    ("TextEditingController", &["TextField"]),
    ("Wrap", &["Flow"]),
    ("ValueKey", &["for"]),
    ("ValueNotifier", &["state"]),
    // Compose
    ("@Composable", &["component"]),
    ("remember", &["state"]),
    ("mutableStateOf", &["state"]),
    ("derivedStateOf", &["computed"]),
    ("LaunchedEffect", &["mount", "watch"]),
    ("DisposableEffect", &["mount", "defer"]),
    ("Modifier", &["View"]),
    ("Modifier.padding", &["View.pad"]),
    ("LazyColumn", &["Column"]),
    ("CompositionLocalProvider", &["context"]),
    ("MaterialTheme", &["theme"]),
    ("BoxWithConstraints", &["self.width"]),
    ("AnimatedVisibility", &["View.enter", "View.exit"]),
    ("animateFloatAsState", &["View.animate"]),
    ("collectAsState", &["service"]),
    ("ViewModel", &["service"]),
    ("StateFlow", &["service"]),
    ("AndroidView", &["platform"]),
    // Vue
    ("ref", &["state"]),
    ("reactive", &["state"]),
    ("watchEffect", &["watch"]),
    ("onMounted", &["mount"]),
    ("onUnmounted", &["defer"]),
    ("useTemplateRef", &["focus"]),
    ("defineProps", &["property"]),
    ("defineEmits", &["event"]),
    ("defineModel", &["bind"]),
    ("v-if", &["if"]),
    ("v-for", &["for"]),
    ("v-model", &["bind"]),
    ("v-show", &["if"]),
    ("v-on", &["on"]),
    ("slot", &["children"]),
    ("provide", &["context"]),
    ("inject", &["context"]),
    ("Teleport", &["Layer"]),
    ("KeepAlive", &["service"]),
    ("Pinia", &["service"]),
    // Svelte
    ("$state", &["state"]),
    ("$derived", &["computed"]),
    ("$effect", &["watch"]),
    ("$props", &["property"]),
    ("$bindable", &["bind"]),
    ("{#each}", &["for"]),
    ("{#await}", &["async", "async computed"]),
    ("{#snippet}", &["Code", "children"]),
    ("bind:value", &["bind"]),
    ("bind:this", &["focus"]),
    ("onDestroy", &["defer"]),
    ("getContext", &["context"]),
    ("writable", &["service"]),
    ("crossfade", &["View.shared"]),
    // CSS
    ("display", &["Row", "Grid"]),
    ("flex", &["Row", "Column"]),
    ("grid-template-columns", &["Grid"]),
    ("grid-template-rows", &["Grid.rows"]),
    ("grid-column", &["View.column_span"]),
    ("auto-fit", &["Tracks"]),
    ("auto-fill", &["Tracks"]),
    ("justify-content", &["Row.justify"]),
    ("align-items", &["Row.align"]),
    ("flex-grow", &["View.fill"]),
    ("flex-wrap", &["Flow"]),
    ("padding", &["View.pad"]),
    ("margin", &["View.pad"]),
    ("gap", &["Row.gap"]),
    ("max-width", &["View.max_width"]),
    ("border-radius", &["View.radius"]),
    ("box-shadow", &["View.shadow"]),
    ("background-color", &["View.background"]),
    ("font-size", &["Font.size"]),
    ("opacity", &["View.opacity"]),
    ("z-index", &["View.z"]),
    (
        "position",
        &[
            "Scroll.position",
            "router.position",
            "location",
            "View.align_self",
            "View.offset_x",
        ],
    ),
    (
        "overflow",
        &["Scroll", "Overflow", "Text.overflow", "View.clip"],
    ),
    ("text-overflow", &["Text.overflow"]),
    ("transition", &["View.animate", "Transition"]),
    ("transform", &["View.scale", "View.rotate"]),
    ("@keyframes", &["View.enter"]),
    ("@media", &["self.width"]),
    (":hover", &["when", "View.hover"]),
    ("linear-gradient", &["gradient"]),
    ("aspect-ratio", &["View.aspect"]),
    ("visibility", &["if", "window"]),
    ("outline", &["Tree", "View.focus_ring"]),
    ("rem", &["px"]),
    // Things in space
    ("three.js", &["Scene3D"]),
    ("WebGL", &["Scene3D"]),
    ("RealityKit", &["Scene3D"]),
    ("Object3D", &["Group"]),
    ("BoxGeometry", &["Mesh"]),
    ("MeshStandardMaterial", &["Material"]),
    ("OrbitControls", &["Camera"]),
];

#[test]
fn names_from_elsewhere_lead_to_what_they_are_here() {
    let project = Project::new();
    let library = Library::new(&project);
    let mut wrong = Vec::new();
    for (name, expected) in NAMES_FROM_ELSEWHERE {
        let found = library.answer(name).map(|_| names(&library, name));
        let found = found.unwrap_or_default();
        let first = &found[..found.len().min(if expected.len() == 1 {
            1
        } else {
            expected.len().max(3)
        })];
        if !expected.iter().all(|name| first.iter().any(|f| f == name)) {
            wrong.push(format!(
                "{name} should lead to {expected:?}, but leads to {found:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_every_view_takes_is_found_by_its_name() {
    let project = Project::new();
    let library = Library::new(&project);
    // `Child.width` comes after it.
    assert_eq!(names(&library, "width")[..2], ["View.width", "Child.width"]);
    assert_eq!(names(&library, "hover")[0], "View.hover");
    let page = text(&library, "radius");
    assert!(
        page.starts_with("radius: Corners = Corners() in component View\n"),
        "{page}"
    );
    // An example shows a view with it, not the constant in `size: .fill`.
    for name in ["radius", "fill", "z", "animate", "click"] {
        let topic = library.named(name)[0];
        let example = library.example(topic).unwrap().text;
        let view = example.split('(').next().unwrap();
        let is_component = |topic: &Topic| {
            let page = library.page(*topic);
            page.is_some_and(|page| page.declarations[0].kind == Kind::Component)
        };
        assert!(
            library.named(view).iter().any(is_component),
            "{name}: {example}"
        );
    }
}

/// An example that shows something else with the same name is worse than none.
#[test]
fn an_example_is_of_the_thing_itself() {
    let project = Project::new();
    let library = Library::new(&project);
    let of = |name: &str| {
        let example = library.example(library.named(name)[0]);
        example.map(|example| example.text)
    };
    for (name, uses) in [
        ("Font.size", "Font("),
        ("Font", "Font"),
        ("Border.color", "Border("),
    ] {
        let example = of(name).unwrap_or_default();
        assert!(example.contains(uses), "{name}: {example}");
    }
    // `icon: .x` is an icon, and has nothing to do with a point.
    let example = of("Point.x").expect("programs move points");
    assert!(
        example.contains(".x") && !example.contains(" .x"),
        "{example}"
    );
    for name in [
        "string.trim",
        "List.sorted",
        "Rect",
        "Rect.width",
        "Font",
        "Date.year",
    ] {
        let example = of(name).unwrap_or_default();
        assert!(!example.starts_with('.'), "{name}: {example}");
        assert!(!example.ends_with([',', '=']), "{name}: {example}");
    }
}

/// The editor shows them while somebody types, and most people never read more.
#[test]
fn everything_that_built_in_views_take_is_described() {
    let project = Project::new();
    let library = Library::new(&project);
    let views = library.pages.iter().filter(|page| page.is_built_in);
    let parts = views.flat_map(|page| {
        page.declarations[0]
            .parts
            .iter()
            .map(|part| (&page.name, part))
    });
    let undescribed: Vec<_> = parts
        .filter(|(_, part)| part.docs.is_empty())
        .map(|(name, part)| format!("{name}.{}", part.name))
        .collect();
    assert!(undescribed.is_empty(), "{undescribed:?}");
}

#[test]
fn what_containers_take_is_found_by_its_name() {
    let project = Project::new();
    let library = Library::new(&project);
    // The first shows what it is, and the others say how they differ.
    let page = text(&library, "gap");
    assert!(
        page.starts_with(
            "gap: px = 0px in component Row\nSpace between the children, never below `0px`."
        ),
        "{page}"
    );
    assert_eq!(page.matches(" in component ").count(), 1, "{page}");
    assert!(
        page.contains("\n  Layer.gap property      Space to the view it is next to"),
        "{page}"
    );
    // `.between` is what one needs next.
    for name in ["justify", "justify-content"] {
        let page = text(&library, name);
        assert!(
            page.starts_with("justify: Justify = .start in component Row\n"),
            "{page}"
        );
    }
    let page = text(&library, "justify");
    assert!(
        page.contains("\nenum Justify\n") && page.contains("\n  between"),
        "{page}"
    );
    assert!(text(&library, "Justify").starts_with("enum Justify\n"));
    // A component is meant before an argument.
    assert!(text(&library, "text").starts_with("component Text\n"));
    // `View` has words for everything, and is the answer to nothing.
    for question in ["center a view", "open a link", "grid with three columns"] {
        assert_ne!(names(&library, question)[0], "View", "{question}");
    }
}

/// What tests see of a view, and what one type has, are noise behind what is meant.
#[test]
fn common_words_have_a_short_answer() {
    let project = Project::new();
    let library = Library::new(&project);
    for name in [
        "value", "text", "width", "label", "color", "size", "open", "selected", "checked",
        "disabled", "items", "children", "icon", "title",
    ] {
        let page = text(&library, name);
        assert!(!page.contains(" in extend Found\n"), "{page}");
        let found = names(&library, name);
        for (i, name) in found.iter().enumerate() {
            assert!(!found[..i].contains(name), "{page}");
        }
    }
    let page = text(&library, "disabled");
    assert!(
        page.starts_with("disabled: bool = false in component View\n"),
        "{page}"
    );
    assert_eq!(page.matches(" in component ").count(), 1, "{page}");
    // Two themes have it, and each has a value for it.
    let page = text(&library, "space.md");
    assert_eq!(page.matches("\n  Base: ").count(), 1, "{page}");
    assert_eq!(names(&library, "title")[0], "Heading");
}

#[test]
fn code_in_a_description_is_a_block() {
    let project = Project::new();
    let library = Library::new(&project);
    let code = "const name: Regex = Regex.of(\"(\\\\w+), (\\\\w+)\")\n";
    let page = text(&library, "Regex.replace_each");
    assert!(
        page.contains(&format!(".\n\n  {code}\n  func turned(")),
        "{page}"
    );
    let page = text(&library, "Regex");
    assert!(
        page.contains(&format!(".\n\n      {code}\n      func turned(")),
        "{page}"
    );
    assert!(!page.contains("```") && !page.contains(" \n"), "{page}");
}

#[test]
fn a_component_has_everything_about_it() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "Button");
    assert!(page.starts_with("component Button\n"), "{page}");
    for part in [
        "busy: bool = false",
        "Shows a spinner in place of the icon",
        "on click()",
        "use Primary",
        "The main action of a screen.",
        "mosaic docs View",
        "examples/",
        "  Button(",
    ] {
        assert!(page.contains(part), "{part:?} is missing in\n{page}");
    }
    // However the name is written.
    assert_eq!(text(&library, "button"), page);
    assert_eq!(text(&library, "text field"), text(&library, "TextField"));
}

/// Nobody finds them without an import, and they don't take what flat views do.
#[test]
fn things_in_space_say_what_to_import_and_what_all_of_them_take() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "Mesh");
    assert!(page.starts_with("component Mesh in scene3d\n"), "{page}");
    assert!(page.contains("mosaic docs ScenePart"), "{page}");
    assert!(!page.contains("mosaic docs View"), "{page}");
    let all = text(&library, "ScenePart");
    assert!(
        all.contains("at: float3 = .zero") && !all.contains("mosaic docs"),
        "{all}"
    );
    // The scene itself has a box in the window.
    let scene = text(&library, "Scene3D");
    assert!(
        scene.starts_with("component Scene3D in scene3d\n"),
        "{scene}"
    );
    assert!(scene.contains("mosaic docs View"), "{scene}");
}

/// What a component of a package is, only its root view says. So both are named, but only where there can be things.
#[test]
fn components_of_a_package_can_be_things() {
    for (import, can_be) in [("import scene3d.{Mesh}\n\n", true), ("", false)] {
        let folder = TestFolder::new(&[
            ("mosaic.toml", "name = \"small\"\nversion = \"1.0.0\"\n"),
            (
                "src/pillars.mos",
                &format!("{import}export component Pillar {{ Mesh(.sphere(1)) }}\n"),
            ),
            (
                "src/main.mos",
                "import pillars.{Pillar}\n\ncomponent Colonnade { Pillar() }\n",
            ),
        ]);
        let workspace = Workspace::open(folder.path()).unwrap();
        let library = Library::of(&workspace);
        for name in ["Pillar", "Colonnade"] {
            let page = text(&library, name);
            assert!(page.contains("mosaic docs View\n"), "{page}");
            assert_eq!(page.contains("mosaic docs ScenePart\n"), can_be, "{page}");
        }
    }
}

#[test]
fn a_word_of_the_language_has_an_explanation_and_an_example() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "draw");
    assert!(
        page.starts_with("draw built into the language\nPaints what views can't show"),
        "{page}"
    );
    assert!(page.contains("\nfor example\n  draw Ring("), "{page}");
    for (question, expected) in [
        ("while", "while, break, continue"),
        ("Codable", "Codable"),
        (".cases", ".cases, .name"),
        ("cases", ".cases, .name"),
        ("async computed", "async computed"),
        ("Hashable", "Equatable, Hashable"),
        ("fr", "fr"),
        ("key", "for, in, key"),
    ] {
        let page = text(&library, question);
        let start = format!("{expected} built into the language\n");
        assert!(page.starts_with(&start), "{question}:\n{page}");
    }
    // A test uses one of them, and a struct has the other.
    let page = text(&library, "with");
    assert!(
        page.contains("test, render, expect, with, at built") && page.contains("\n.with built"),
        "{page}"
    );
    // What the library adds to a type comes after it, and `Set` isn't `set`.
    let page = text(&library, "Ratio");
    assert!(page.starts_with("Ratio built"), "{page}");
    assert!(page.contains("\nextend Ratio\n  func clamp("), "{page}");
    assert!(!page.contains("examples/"), "{page}");
    assert!(!text(&library, "Set").contains("built into the language"));

    let json = library.answer("draw").unwrap().json();
    let get = |path: &str| json.at(path).and_then(Json::as_str);
    assert_eq!(get("shown.0.name"), Some("draw"));
    assert_eq!(get("shown.0.kind"), Some("word"));
    assert!(get("shown.0.example.text").is_some_and(|text| text.starts_with("draw Ring(")));
}

/// The specification lists all words. What isn't one of them must not be explained as if it were.
#[test]
fn every_word_of_the_language_is_explained() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/src/chapters/02-lexical.typ"
    );
    let chapter = std::fs::read_to_string(path).unwrap();
    let (_, chapter) = chapter.split_once("\nhard-keyword ").unwrap();
    let (hard, chapter) = chapter.split_once("```").unwrap();
    let (_, table) = chapter.split_once("[Contextual keywords]").unwrap();
    let (contextual, _) = table.split_once("\n)").unwrap();
    let words = |text: &str| -> Vec<String> {
        let words = text.split('"').skip(1).step_by(2);
        words.map(str::to_owned).collect()
    };
    let mut words = [words(hard), words(contextual)].concat();
    assert!(words.len() > 80, "{words:?}");
    words.push("self".into());

    let known: Vec<_> = language::ENTRIES
        .iter()
        .flat_map(|entry| &entry.names)
        .collect();
    let missing: Vec<_> = words
        .iter()
        .filter(|word| !known.contains(&&word.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "`src/docs/language.md` doesn't explain {missing:?}"
    );
    for entry in language::ENTRIES.iter().filter(|e| e.kind == "word") {
        for word in entry.names.iter().flat_map(|name| name.split(' ')) {
            assert!(words.iter().any(|known| known == word), "`{word}`");
        }
    }
}

#[test]
fn examples_of_the_language_are_right() {
    for entry in language::ENTRIES.iter() {
        let name = entry.names[0];
        assert!(["word", "type", "trait", "member"].contains(&entry.kind));
        // Somebody who asks for a word wants an answer, not a chapter.
        let length = entry.docs.chars().count();
        assert!((20..=360).contains(&length), "{name} has {length}");
        assert!(!entry.docs.contains('\n'), "{name}");
        let Some(example) = entry.example else {
            assert_eq!(name, "intrinsic");
            continue;
        };
        assert!(example.lines().count() <= 18, "{name}");
        let text = format!("{example}\n");
        assert_eq!(crate::format::format_text(&text).as_ref(), Ok(&text));
        let project = Project::single("example.mos", text.as_str());
        let problems = mosaic_check::check(&project).diagnostics;
        assert!(problems.is_empty(), "{name}: {problems:#?}");
    }
}

#[test]
fn signatures_and_descriptions_are_whole() {
    let project = Project::new();
    let library = Library::new(&project);
    for page in &library.pages {
        let text = text(&library, &page.name);
        assert!(!text.contains('\u{fffd}'), "{text}");
    }
    let page = text(&library, "TableColumn");
    assert!(page.contains("view: ((T) -> View)? = none"), "{page}");
    assert!(page.contains("order: ((T, T) -> Order)? = none"), "{page}");
}

#[test]
fn a_type_has_all_its_functions() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "List");
    for part in [
        "func sorted() -> List<T>",
        "extend<T: Comparable> List<T>",
        "computed count: int",
        "func map<U>(",
        // Of lists of strings.
        "func join(",
    ] {
        assert!(page.contains(part), "{part:?} is missing in\n{page}");
    }
    let page = text(&library, "List.sorted");
    assert!(
        page.contains("func sorted() -> List<T> in extend<T: Comparable> List<T>"),
        "{page}"
    );
    // Each of the two is shown by its own example.
    assert_eq!(page.matches("\nexamples/").count(), 2, "{page}");
    assert!(page.contains(".sorted()\n"), "{page}");
}

#[test]
fn several_numbers_have_their_functions() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "float3");
    for part in ["func dot(other: float3) -> float", "computed length: float"] {
        assert!(page.contains(part), "{part:?} is missing in\n{page}");
    }
}

/// `File` is what the service `files` gives, and in `markdown` a text with its head.
#[test]
fn two_things_with_one_name() {
    let mut project = Project::new();
    let library = Library::new(&project);
    let one = |question: &str| {
        let docs = library.answer(question).unwrap();
        let json = docs.json();
        let shown = json.get("shown").and_then(Json::as_arr).unwrap();
        let field = |of: &Json, key: &str| of.get(key).and_then(Json::as_str).map(str::to_owned);
        let asks = shown.iter().map(|page| field(page, "ask"));
        (docs.text(Style::default()), asks.collect::<Vec<_>>())
    };
    let (page, asks) = one("File");
    assert!(page.starts_with("struct File\n"), "{page}");
    assert!(page.contains("\nstruct File<T> in markdown\n"), "{page}");
    let ways = "\n`mosaic docs files.File` and `mosaic docs markdown.File` show one of them each\n";
    assert!(page.contains(&ways.replace('`', "")), "{page}");
    let both = ["files.File", "markdown.File"].map(|ask| Some(ask.to_owned()));
    assert_eq!(asks, both);
    for (question, head) in [
        ("files.File", "struct File\n"),
        ("std.files.File", "struct File\n"),
        ("markdown.File", "struct File<T> in markdown\n"),
        ("std.markdown.File", "struct File<T> in markdown\n"),
        ("time.Date", "struct Date\n"),
        ("binary.encode", "func std.binary.encode<"),
    ] {
        let (page, asks) = one(question);
        assert!(page.starts_with(head), "{question}: {page}");
        assert_eq!(asks.len(), 1, "{question}");
        assert!(!page.contains("show one of them"), "{page}");
    }
    // What only one thing is called needs nothing in front.
    let (page, asks) = one("Button");
    assert_eq!(asks, [None], "{page}");
    let overview = library.answer("").unwrap();
    let page = overview.text(Style::default());
    assert!(page.contains("markdown.File"), "{page}");
    // What the overview says of each thing is enough to get it alone.
    let json = overview.json();
    for page in json.get("found").and_then(Json::as_arr).unwrap() {
        if let Some(ask) = page.get("ask").and_then(Json::as_str) {
            assert_eq!(one(ask).1, [Some(ask.to_owned())]);
        }
    }

    project.use_small_prelude();
    let library = Library::new(&project);
    for (question, import) in [
        ("files.File", "import std.files.{File}\n"),
        ("markdown.Document", "import std.markdown.{Document}\n"),
    ] {
        let page = text(&library, question);
        assert!(page.starts_with(import), "{page}");
    }
}

/// Whoever says what a thing is means that, and not a function with the same name.
#[test]
fn a_name_with_what_it_is() {
    let project = Project::new();
    let library = Library::new(&project);
    for (question, expected) in [
        ("Words", "Words"),
        ("type Words", "Words"),
        ("component Button", "Button"),
        ("enum Order", "Order"),
        ("type Order", "Order"),
        ("service storage", "storage"),
        ("func save", "storage.save"),
    ] {
        let found = names(&library, question);
        assert!(
            found.iter().take(2).any(|name| name == expected),
            "{question}: {found:?}"
        );
    }
    let page = text(&library, "type Words");
    assert!(
        page.starts_with("Words built into the language\n"),
        "{page}"
    );
    let in_one_line = page.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(in_one_line.contains("{ one = "), "{page}");
}

#[test]
fn functions_beside_a_service_belong_to_it() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "storage");
    for head in [
        "  func save<T: Codable>(key: string, value: T)",
        "  func load<T: Codable>(key: string) -> T?",
    ] {
        assert!(page.contains(head), "{head:?} is missing in\n{page}");
    }
    assert!(!page.contains("needs {"), "{page}");
    let page = text(&library, "storage.load");
    assert!(
        page.starts_with("func load<T: Codable>(key: string) -> T? in service storage\n"),
        "{page}"
    );
    let page = text(&library, "http");
    for name in ["download", "upload", "subscribe"] {
        assert!(page.contains(&format!("  async func {name}(")), "{page}");
        let page = text(&library, &format!("http.{name}"));
        assert!(page.starts_with(&format!("async func {name}(")), "{page}");
        assert!(page.contains("in service http\n"), "{page}");
    }
}

#[test]
fn services_are_shown_at_work() {
    let project = Project::new();
    let library = Library::new(&project);
    let example = library.example(library.named("clock")[0]).unwrap();
    assert!(example.text.contains("clock."), "{example:?}");
}

#[test]
fn tokens_with_their_values() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "tokens");
    assert!(page.contains("look.hue: Hue = 260.0"), "{page}");
    assert!(page.contains("color.accent: Color"), "{page}");
    let page = text(&library, "color.accent");
    assert!(
        page.contains("The main action, and what is switched on."),
        "{page}"
    );
    assert!(page.contains("Base: if look.dark {"), "{page}");
}

#[test]
fn every_component_can_be_shown() {
    let project = Project::new();
    let library = Library::new(&project);
    let mut without_example = Vec::new();
    for (i, page) in library.pages.iter().enumerate() {
        let topic = Topic::Page(i);
        let text = text(&library, &page.name);
        assert!(
            text.contains(&page.name) && !text.contains("(abi)") && !text.contains(" abi\n"),
            "{text}"
        );
        // Tests show what `cli.show` shows, and programs never do.
        let is_shown = !["View", "ScenePart", "CliView"].contains(&&*page.name);
        if page.declarations[0].kind == Kind::Component && is_shown {
            match library.example(topic) {
                Some(example) => assert!(example.text.contains(&page.name), "{example:?}"),
                // Some have one in their description.
                None if text.contains(&format!("\n  {}(", page.name)) => {}
                None => without_example.push(page.name.as_str()),
            }
        }
    }
    assert!(examples::programs().len() > 10);
    assert!(
        without_example.is_empty(),
        "no example program uses {without_example:?}. Show them in `src/docs/gallery.mos`"
    );
}

/// What is shown as an example has to work.
#[test]
fn the_gallery_is_right() {
    let text = examples::GALLERY;
    assert_eq!(crate::format::format_text(text).as_deref(), Ok(text));
    let mut project = Project::single("gallery.mos", text);
    let chair = include_bytes!("../../../mosaic_3d/tests/chair.glb");
    let package = project.root().unwrap();
    project.add_asset(package, "chair.glb", &chair[..]);
    let problems = mosaic_check::check(&project).diagnostics;
    assert!(problems.is_empty(), "{problems:#?}");
    let library = Library::new(&project);
    let titles = text
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("// "));
    for name in titles.flat_map(|names| names.split(", ")) {
        let topic = library.named(name)[0];
        let example = library.example(topic).unwrap();
        assert_eq!(example.place, None, "{name}");
        assert!(
            example.text.lines().count() <= 14 && !example.text.starts_with(' '),
            "{example:?}"
        );
    }
}

#[test]
fn an_overview_of_everything() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "");
    for name in [
        "Button",
        "clock",
        "List",
        "gradient",
        "json.decode",
        "asset.text",
        "gesture",
        "Codable",
    ] {
        assert!(page.contains(name), "{name} is missing in\n{page}");
    }
    assert!(!page.contains("arrow_down"), "{page}");
}

/// The compiler makes what `markdown.files` gives, and people see a function like any other.
#[test]
fn a_folder_of_texts() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "markdown.files");
    let head =
        "markdown.files<T>(folder: string, at: ((string) -> string)? = none) -> List<File<T>>";
    assert!(page.contains(head), "{page}");
    for hidden in ["Source", "found<", "asset_address"] {
        assert!(!page.contains(hidden), "{page}");
    }
}

#[test]
fn a_package_comes_before_the_library() {
    let folder = TestFolder::new(&[
        (
            "mosaic.toml",
            "name = \"small\"\nversion = \"1.0.0\"\n[dependencies]\nother = { path = \"other\" }\n",
        ),
        (
            "other/mosaic.toml",
            "name = \"other\"\nversion = \"0.1.0\"\n",
        ),
        (
            "other/src/x.mos",
            "/// Shown for a whale.\nexport component Whale {}\ncomponent Hidden {}\n",
        ),
        (
            "src/main.mos",
            "/// Our own button.\ncomponent Button { property size_of_whale: int = 1 }\n\ncomponent Main { Button(size_of_whale: 3) }\n\nservice sea { state depth = 0 func set_state(depth: int) { self.depth = depth } }\n",
        ),
    ]);
    let workspace = Workspace::open(folder.path()).unwrap();
    let library = Library::of(&workspace);
    let page = text(&library, "Button");
    assert!(
        page.starts_with("component Button in small\nOur own button.\n"),
        "{page}"
    );
    assert!(page.contains("Does something when pressed"), "{page}");
    assert!(page.contains("mosaic docs small.Button and mosaic docs ui.Button show one"));
    let own = text(&library, "small.Button");
    assert!(own.starts_with("component Button in small\n"), "{own}");
    assert!(!own.contains("\n  use Primary  "), "{own}");
    // The looks of the library are for its own button.
    assert_eq!(page.matches("\n  use Primary  ").count(), 1, "{page}");
    assert_eq!(names(&library, "whale")[0], "Whale");
    assert_eq!(names(&library, "size of a whale")[0], "Button");
    assert!(library.named("Hidden").is_empty());
    // Only `setState` is a name from elsewhere.
    assert_eq!(names(&library, "set_state")[0], "sea.set_state");
    assert_eq!(names(&library, "setState")[0], "state");

    let json = library.answer("Whale").unwrap().json();
    let get = |path: &str| json.at(path).and_then(Json::as_str);
    assert_eq!(get("shown.0.package"), Some("other"));
    assert_eq!(
        get("shown.0.declarations.0.docs"),
        Some("Shown for a whale.")
    );
}

#[test]
fn nothing_is_an_answer_that_helps() {
    let project = Project::new();
    let library = Library::new(&project);
    let failure = library.answer("qqqqqqqq").unwrap_err();
    assert_eq!(failure.exit, Exit::Usage);
    assert_eq!(failure.hints.len(), 1);
}

#[test]
fn sounds_are_not_there_yet() {
    let project = Project::new();
    let library = Library::new(&project);
    for question in ["play a sound", "audio", "Music"] {
        let failure = library.answer(question).unwrap_err();
        assert!(
            failure.message.contains("sounds"),
            "{question}: {failure:?}"
        );
        assert!(failure.hints[0].contains("mosaic docs extern"));
    }
}

/// An example with the same name that means something else is worse than none.
#[test]
fn examples_mean_what_was_asked_for() {
    let project = Project::new();
    let library = Library::new(&project);
    let example = |name: &str| {
        let topics = library.named(name).into_iter();
        let topic = topics.max_by_key(|topic| matches!(topic, Topic::Page(_)));
        library.example(topic.unwrap())
    };
    for (i, page) in library.pages.iter().enumerate() {
        let Some(example) = library.example(Topic::Page(i)) else {
            continue;
        };
        let text = &example.text;
        assert!(!text.starts_with("import "), "{}: {text}", page.name);
        let is_only_declared = text.starts_with("property ") && !text.contains(" = ");
        assert!(!is_only_declared, "{}: {text}", page.name);
        // What a file calls by the name itself is something else.
        if let Some((path, _)) = &example.place {
            let mut programs = examples::programs().iter();
            let shipped = programs.find(|(known, _)| known == path);
            let names = match shipped {
                Some((_, text)) => names_of(&Project::single("example.mos", *text), "example.mos"),
                None => names_of(&project, path),
            };
            assert!(!names.contains(&page.name), "{path}:\n{text}");
        }
    }
    // Programs have values, types and modules of their own with these names.
    for (name, expected) in [
        ("files", "files."),
        ("Result", "Result"),
        ("Axis", "axis: ."),
        ("Cursor", "cursor: ."),
    ] {
        let text = example(name).unwrap().text;
        assert!(text.contains(expected), "{name}:\n{text}");
    }
}

/// What a file declares and imports.
fn names_of(project: &Project, path: &str) -> Vec<String> {
    let file = project.find(path).unwrap();
    let module = &project.parsed(file).module;
    let declared = declarations(project.sources(), file, module).into_iter();
    let declared = declared.filter(|found| found.kind != Kind::Extend);
    let imported = module.items.iter().flat_map(|item| match &item.kind {
        // This is the library itself.
        mosaic_syntax::ast::ItemKind::Import(import)
            if (import.path.first()).is_some_and(|first| first.name == "std") =>
        {
            Vec::new()
        }
        mosaic_syntax::ast::ItemKind::Import(import) => {
            let names = import.names.iter().flatten();
            let names = names.map(|name| name.alias.unwrap_or(name.name));
            let whole = import.names.is_none().then(|| import.path.last().copied());
            names
                .chain(whole.flatten())
                .map(|name| name.name.to_string())
                .collect()
        }
        _ => Vec::new(),
    });
    declared.map(|found| found.name).chain(imported).collect()
}

#[test]
fn a_component_says_what_it_needs_around_it() {
    let folder = TestFolder::package(
        "\
context chosen: string
context usual: int = 1
service store { func save(text: string) }

export component Option {
  consume chosen, usual
  Text(\"$chosen $usual\")
}

export component Group {
  property children: View
  provide chosen = \"a\" { Column { children } }
}

export component Pair {
  consume store
  Column {
    Option()
    Button(\"Save\", on click => store.save(\"a\"))
  }
}

export component Done {
  Group { Option() }
}
",
    );
    let workspace = Workspace::open(folder.path()).unwrap();
    let library = Library::of(&workspace);
    let needs = |name: &str| {
        let page = text(&library, name);
        let line = page.lines().find(|line| line.starts_with("needs "));
        line.unwrap_or_default().to_owned()
    };
    let end = ", which something around it has to provide";
    assert_eq!(needs("Option"), format!("needs chosen{end}"));
    assert_eq!(needs("Pair"), format!("needs store and chosen{end}"));
    assert_eq!(needs("Group"), "");
    assert_eq!(needs("Done"), "");
}

#[test]
fn examples_of_a_package_are_from_it() {
    let folder = TestFolder::package(
        "/// One of 52.
struct Card { suit: string rank: int = 1 }

component App { property card: Card Text(card.suit) }

component Label { property card: Card Text(card.suit) }

struct Toast { bread: string }

component Hand {
  let ace = Card(suit: \"spades\")
  Label(ace)
}
",
    );
    let workspace = Workspace::open(folder.path()).unwrap();
    let library = Library::of(&workspace);
    let example = |name: &str| library.example(library.named(name)[0]);
    let text = |name| example(name).unwrap().text;
    assert_eq!(text("Card"), "let ace = Card(suit: \"spades\")");
    assert_eq!(text("Label"), "Label(ace)");
    // The library and its examples have both, but not these.
    assert_eq!(example("App"), None);
    assert_eq!(example("Toast"), None);
}

/// With the small prelude, names are found in modules.
#[test]
fn the_modules_of_the_library() {
    let mut project = Project::new();
    project.use_small_prelude();
    let library = Library::new(&project);
    for (question, there, elsewhere) in [
        ("std", ["std.ui", "std.num", "std.prelude"], "Checkbox"),
        ("std.num", ["Summable", "clamp", "Random"], "Checkbox"),
        ("std.ui", ["Button", "Base", "Primary"], "Summable"),
        ("std.markdown", ["Document", "files", "Block"], "Checkbox"),
        ("std.prelude", ["Row", "Equatable", "clock"], "Checkbox"),
    ] {
        let page = text(&library, question);
        for name in there {
            assert!(page.contains(name), "{name} is missing in\n{page}");
        }
        assert!(!page.contains(elsewhere), "{page}");
    }
}
