//! Components as elements for pages that somebody else writes, `<books-review stars="4">`, by `docs/design/web-parts.md`.
//!
//! [`Parts::of`] finds a name for everything that JavaScript sees, says what can't cross, and writes the types. [`crate::Entry::Parts`] makes the script.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use mosaic_base::{Diagnostic, SourceMap, Span, Symbol};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{Component, Dim, Expr, ExprKind, FuncBody, Program, ServiceId, Ty, TyId, print};

/// What a page gets from a package.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Parts {
    /// What names and keys begin with: `books`.
    pub(crate) package: String,
    /// `books 1.0.0`
    pub(crate) about: String,
    pub(crate) all: Vec<Element>,
    types: String,
}

/// An exported component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Element {
    /// [`Component::path`].
    pub path: Symbol,
    pub tag: String,
    /// In the order of the component.
    pub props: Vec<Property>,
    pub events: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Property {
    /// `isNew`
    pub field: String,
    /// `is-new`, if a text can say its value.
    pub attribute: Option<String>,
    /// How that is read, as `readAttribute` in `runtime/src/part.js` has it.
    pub kind: u32,
    /// An `int`.
    pub says: String,
    /// It has no default.
    pub is_needed: bool,
}

/// The fields of `Element`, `Node`, `EventTarget`, `HTMLElement` and every object, but `title`. A component can't have others in their place: pages and
/// frameworks use them.
const FIELDS: &str = "
    accessKey accessKeyLabel addEventListener after animate append appendChild attachInternals attachShadow attributeStyleMap attributes autocapitalize autocorrect
    autofocus baseURI before blur checkVisibility childElementCount childNodes children classList className click clientHeight clientLeft clientTop clientWidth
    cloneNode closest compareDocumentPosition computedStyleMap constructor contains contentEditable currentCSSZoom customElementRegistry dataset dir dispatchEvent
    draggable editContext elementTiming enterKeyHint firstChild firstElementChild focus getAnimations getAttribute getAttributeNS getAttributeNames getAttributeNode
    getAttributeNodeNS getBoundingClientRect getBoxQuads getClientRects getElementsByClassName getElementsByTagName getElementsByTagNameNS getHTML getRootNode
    hasAttribute hasAttributeNS hasAttributes hasChildNodes hasOwnProperty hasPointerCapture hidden hidePopover id inert innerHTML innerText inputMode
    insertAdjacentElement insertAdjacentHTML insertAdjacentText insertBefore isConnected isContentEditable isDefaultNamespace isEqualNode isPrototypeOf isSameNode
    lang lastChild lastElementChild localName lookupNamespaceURI lookupPrefix matches moveBefore namespaceURI nextElementSibling nextSibling nodeName nodeType nodeValue
    nonce normalize offsetHeight offsetLeft offsetParent offsetTop offsetWidth outerHTML outerText ownerDocument parentElement parentNode part popover prefix prepend
    previousElementSibling previousSibling propertyIsEnumerable pseudo querySelector querySelectorAll releasePointerCapture remove removeAttribute removeAttributeNS
    removeAttributeNode removeChild removeEventListener replaceChild replaceChildren replaceWith requestFullscreen requestPointerLock role scroll scrollBy scrollHeight
    scrollIntoView scrollLeft scrollLeftMax scrollParent scrollTo scrollTop scrollTopMax scrollWidth setAttribute setAttributeNS setAttributeNode setAttributeNodeNS
    setCapture setHTML setHTMLUnsafe setPointerCapture shadowRoot showPopover slot spellcheck style tabIndex tagName textContent toLocaleString toString
    toggleAttribute togglePopover translate valueOf virtualKeyboardPolicy when writingSuggestions
    class is
    connectedCallback connectedMoveCallback disconnectedCallback adoptedCallback attributeChangedCallback";

/// What follows `aria` in fields such as `ariaLabel`, and `on` in `onclick`, would be long lists that browsers add to. These are all that begin so.
fn is_of_elements(field: &str) -> bool {
    let is_aria = field
        .strip_prefix("aria")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
    let is_handler = field
        .strip_prefix("on")
        .is_some_and(|event| EVENTS.split_whitespace().any(|name| name == event));
    is_aria || is_handler || FIELDS.split_whitespace().any(|name| name == field)
}

/// Events for which every element has a field such as `onclick`.
const EVENTS: &str = "
    abort animationcancel animationend animationiteration animationstart auxclick beforeinput beforematch beforetoggle beforexrselect blur cancel canplay
    canplaythrough change click close command contentvisibilityautostatechange contextlost contextmenu contextrestored copy cuechange cut dblclick drag dragend
    dragenter dragleave dragover dragstart drop durationchange emptied ended error focus formdata fullscreenchange fullscreenerror gotpointercapture input invalid
    keydown keypress keyup load loadeddata loadedmetadata loadstart lostpointercapture mousedown mouseenter mouseleave mousemove mouseout mouseover mouseup mousewheel
    paste pause play playing pointercancel pointerdown pointerenter pointerleave pointermove pointerout pointerover pointerrawupdate pointerup progress ratechange
    reset resize scroll scrollend scrollsnapchange scrollsnapchanging search securitypolicyviolation seeked seeking select selectionchange selectstart slotchange
    stalled submit suspend timeupdate toggle touchcancel touchend touchmove touchstart transitioncancel transitionend transitionrun transitionstart volumechange
    waiting webkitanimationend webkitanimationiteration webkitanimationstart webkittransitionend wheel";

/// Names with a `-` that aren't for elements of others.
const TAGS: [&str; 8] = [
    "annotation-xml",
    "color-profile",
    "font-face",
    "font-face-src",
    "font-face-uri",
    "font-face-format",
    "font-face-name",
    "missing-glyph",
];

/// `track-row` for `TrackRow`, `url-field` for `URLField`, and `is-new` for `is_new`.
fn dashed(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, c) in letters.iter().enumerate() {
        let before = i.checked_sub(1).map(|at| letters[at]);
        let ends_a_word = letters.get(i + 1).is_some_and(|next| next.is_lowercase());
        let starts =
            c.is_uppercase() && before.is_some_and(|before| !before.is_uppercase() || ends_a_word);
        let is_gap = !c.is_alphanumeric();
        if (starts || is_gap) && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if !is_gap {
            out.extend(c.to_lowercase());
        }
    }
    out.truncate(out.trim_end_matches('-').len());
    out
}

/// The words of a name with `-`, each with a capital letter.
fn capitals(dashed: &str) -> String {
    let words = dashed.split('-').map(|word| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    });
    words.collect()
}

/// `isNew` for `is-new`.
fn field(dashed: &str) -> String {
    let (first, rest) = dashed.split_once('-').unwrap_or((dashed, ""));
    first.to_owned() + &capitals(rest)
}

/// What the names of elements can begin with, from the name of a package: `books` for `Books`, and `lib-3-d` for `3D`.
pub fn package_name(name: &str) -> String {
    let plain: String = (name.chars())
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let name = dashed(&plain);
    match name.chars().next() {
        Some(c) if c.is_ascii_lowercase() => name,
        Some(_) => format!("lib-{name}"),
        None => "lib".to_owned(),
    }
}

/// The name without that of its module.
fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The type below refinements.
fn base(program: &Program, mut ty: TyId) -> TyId {
    while let Ty::Refined(id) = program.types.get(ty) {
        ty = program.refined[*id].base;
    }
    ty
}

/// Whether no case has a value.
fn is_plain(program: &Program, id: mosaic_ir::EnumId) -> bool {
    let mut cases = program.enums[id].cases.iter();
    cases.all(|case| case.payload.is_empty())
}

/// What JavaScript has nothing like, in a type or in what it is made of.
fn wrong_in(program: &Program, ty: TyId, seen: &mut HashSet<TyId>) -> Option<&'static str> {
    let ty = base(program, ty);
    if !seen.insert(ty) {
        return None;
    }
    let mut any = |parts: &[TyId]| {
        let mut parts = parts.iter();
        parts.find_map(|ty| wrong_in(program, *ty, seen))
    };
    match program.types.get(ty) {
        Ty::Bool
        | Ty::Char
        | Ty::Str
        | Ty::Color
        | Ty::Int(_)
        | Ty::Float
        | Ty::Float32
        | Ty::Dim(_) => None,
        Ty::Optional(of) | Ty::List(of) | Ty::Set(of) => any(&[*of]),
        Ty::Map(key, of) => any(&[*key, *of]),
        Ty::Tuple(parts) => any(parts),
        Ty::Struct(id, _) => {
            let fields = program.structs[*id].fields.iter();
            any(&fields.map(|field| field.ty).collect::<Vec<_>>())
        }
        Ty::Enum(id, _) if is_plain(program, *id) => None,
        Ty::Enum(..) => Some("an enum whose cases have values"),
        Ty::Func { .. } => Some("a function"),
        Ty::View => Some("a view"),
        _ => Some("something that only Mosaic can look into"),
    }
}

/// How an attribute says a value of a type, by `readAttribute` in `runtime/src/part.js`.
fn kind_of(program: &Program, ty: TyId) -> Option<u32> {
    match program.types.get(base(program, ty)) {
        Ty::Optional(of) => kind_of(program, *of),
        Ty::Str | Ty::Char => Some(0),
        Ty::Enum(id, _) if is_plain(program, *id) => Some(0),
        Ty::Bool => Some(1),
        Ty::Int(ty) if ty.bits() == 64 => Some(3),
        Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) => Some(2),
        _ => None,
    }
}

fn unsupported(at: Span, what: &str) -> Diagnostic {
    let message = format!("parts of other pages can't have this yet: {what}");
    Diagnostic::error("program.unsupported", at, message)
}

impl Parts {
    /// What a page gets from the exported components with these [paths](Component::path). The program is the result of `mono`, before `opt`.
    ///
    /// # Errors
    /// What can't cross to JavaScript, names that can't be there, and what parts of pages can't have yet, each with its place.
    pub fn of(
        program: &Program,
        sources: Option<&SourceMap>,
        (package, version): (&str, &str),
        paths: &[Symbol],
    ) -> Result<Self, Vec<Diagnostic>> {
        let package = package_name(package);
        let mut found = not_yet(program, sources);
        let mut types = Types::new(program);
        let mut all = Vec::with_capacity(paths.len());
        let mut tags: HashMap<String, Span> = HashMap::new();
        for path in paths {
            let mut comps = program.comps.iter();
            let Some(comp) = comps.find(|comp| comp.path == *path) else {
                continue;
            };
            let element = element(program, comp, &package, &mut found);
            if let Some(first) = tags.insert(element.tag.clone(), comp.span) {
                let message = format!("two exports are called `<{}>`", element.tag);
                let wrong = Diagnostic::error("export.name", comp.span, message);
                found.push(wrong.label(first, "the first one is here"));
            }
            if found.is_empty() {
                types.element(comp, &element);
            }
            all.push(element);
        }
        if !found.is_empty() {
            return Err(found);
        }
        Ok(Self {
            about: format!("{package} {version}"),
            package,
            all,
            types: types.finish(),
        })
    }

    /// `index.d.ts`
    pub fn types(&self) -> &str {
        &self.types
    }

    /// The names of the elements: `books-review`.
    pub fn tags(&self) -> impl Iterator<Item = &str> {
        self.all.iter().map(|element| element.tag.as_str())
    }
}

/// The names of a component and what belongs to it. Adds what is wrong with it.
fn element(
    program: &Program,
    comp: &Component,
    package: &str,
    found: &mut Vec<Diagnostic>,
) -> Element {
    let name = last(comp.name.as_str());
    let mut tag = dashed(name);
    if !tag.contains('-') || TAGS.contains(&&*tag) {
        tag = format!("{package}-{tag}");
    }
    let mut props = Vec::with_capacity(comp.props.len());
    let mut seen: HashMap<String, Span> = HashMap::new();
    for prop in &comp.props {
        let cell = &comp.cells[prop.cell];
        let own = cell.name.as_str();
        let attribute = dashed(own);
        let field = field(&attribute);
        let shown = base(program, cell.ty);
        let shown = match program.types.get(shown) {
            Ty::Optional(of) => base(program, *of),
            _ => shown,
        };
        let is_text = *program.types.get(shown) == Ty::Str;
        if *program.types.get(shown) == Ty::View {
            found.push(unsupported(
                cell.span,
                &format!("the view `{own}` of `{name}`"),
            ));
        } else if let Some(what) = wrong_in(program, cell.ty, &mut HashSet::new()) {
            let is_it = !matches!(
                program.types.get(shown),
                Ty::List(_) | Ty::Set(_) | Ty::Map(..) | Ty::Tuple(_) | Ty::Struct(..)
            );
            let how = if is_it { "it is" } else { "in it is" };
            let message =
                format!("the property `{own}` of `{name}` can't cross to JavaScript: {how} {what}");
            found.push(Diagnostic::error("export.type", cell.span, message));
        }
        if is_of_elements(&field) {
            let message = format!(
                "the property `{own}` of `{name}` can't have this name in a web component: every element has `{field}`"
            );
            let help = format!(
                "call it `{}_{own}`, for example",
                dashed(name).replace('-', "_")
            );
            let wrong = Diagnostic::error("export.name", cell.span, message);
            found.push(wrong.note(help));
        } else if field == "title" && !is_text {
            let message = format!(
                "the property `title` of `{name}` has to be a `string` in a web component: every element has a `title`, which is a text"
            );
            found.push(Diagnostic::error("export.name", cell.span, message));
        }
        if let Some(first) = seen.insert(field.clone(), cell.span) {
            let message = format!("two properties of `{name}` are called `{field}` in JavaScript");
            let wrong = Diagnostic::error("export.name", cell.span, message);
            found.push(wrong.label(first, "the first one is here"));
        }
        let kind = kind_of(program, cell.ty);
        let ty = print::ty(program, cell.ty);
        let is_vowel = ty.starts_with(|c: char| "aeiouAEIO".contains(c));
        props.push(Property {
            field,
            attribute: kind.is_some().then_some(attribute),
            kind: kind.unwrap_or_default(),
            says: format!("{} `{ty}`", if is_vowel { "an" } else { "a" }),
            is_needed: prop.default.is_none() && !matches!(program.types.get(cell.ty), Ty::Bool),
        });
    }
    let mut events = Vec::with_capacity(comp.events.len());
    let mut seen: HashMap<String, Span> = HashMap::new();
    for event in &comp.events {
        let own = event.name.as_str();
        let sent = dashed(own);
        for (param, ty) in &event.params {
            if let Some(what) = wrong_in(program, *ty, &mut HashSet::new()) {
                let message = format!(
                    "`{param}` of the event `{own}` of `{name}` can't cross to JavaScript: it is or has {what}"
                );
                found.push(Diagnostic::error("export.type", event.span, message));
            }
        }
        if sent == "error" {
            let message = format!(
                "the event `error` of `{name}` can't have this name in a web component: every element of Mosaic sends it when the program has stopped"
            );
            let wrong = Diagnostic::error("export.name", event.span, message);
            found.push(wrong.note("call it `failed`, for example"));
        }
        if let Some(first) = seen.insert(sent.clone(), event.span) {
            let message = format!("two events of `{name}` are called `{sent}` in JavaScript");
            let wrong = Diagnostic::error("export.name", event.span, message);
            found.push(wrong.label(first, "the first one is here"));
        }
        events.push(sent);
    }
    Element {
        path: comp.path,
        tag,
        props,
        events,
    }
}

/// What can be seen before anything is generated and can't be in a part of a page yet.
fn not_yet(program: &Program, sources: Option<&SourceMap>) -> Vec<Diagnostic> {
    struct Pictures<'p>(&'p Program, Vec<Span>);
    impl Visitor for Pictures<'_> {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Call(id, _, values) = &e.kind
                && let FuncBody::Intrinsic(name) = &self.0.funcs[*id].body
                && matches!(name.as_str(), "asset" | "asset_address")
                && matches!(&values[..], [path] if matches!(path.kind, ExprKind::Const(_)))
                && !self.1.contains(&e.span)
            {
                self.1.push(e.span);
            }
            walk::walk_expr(self, e);
        }
    }
    let mut found = Vec::new();
    if program.languages.len() > 1 {
        let at = program
            .app
            .as_ref()
            .map_or_else(Span::default, |app| app.span);
        found.push(unsupported(at, "more than one language"));
    }
    let mut pictures = Pictures(program, Vec::new());
    walk::walk_program(&mut pictures, program);
    let pictures = pictures.1.into_iter();
    found.extend(pictures.map(|at| unsupported(at, "a picture of the package")));
    if let Some((router, _)) = program.library_service("router") {
        let is_own = |at: Span| {
            sources.is_none_or(|sources| !sources.file(at.file).path.starts_with("std/"))
        };
        let users = |service: ServiceId| {
            let users = program.comps.iter();
            users.filter(move |comp| comp.consumes.contains(&service))
        };
        let own = |service| users(service).find(|comp| is_own(comp.span));
        // What the program has itself comes first, also if it only uses something in the library that uses this.
        let between = || {
            let services = program.services.iter_enumerated();
            services
                .filter(|(_, service)| {
                    let made = service.default.map(|comp| &program.comps[comp]);
                    made.is_some_and(|comp| comp.consumes.contains(&router))
                })
                .find_map(|(id, service)| Some((own(id)?, Some(service.name))))
        };
        let user = (own(router).map(|comp| (comp, None)))
            .or_else(between)
            .or_else(|| users(router).next().map(|comp| (comp, None)));
        let message = match &user {
            Some((comp, None)) => format!("`{}` uses `router`", last(comp.name.as_str())),
            Some((comp, Some(service))) => {
                let name = last(comp.name.as_str());
                format!("`{name}` uses `{service}`, which uses `router`")
            }
            None => "a function uses `router`".to_owned(),
        };
        let way = match user {
            Some((_, Some(_))) => "the page can hear it, and tell the component in a property",
            _ => "an event can tell the page where to go",
        };
        let at = user.map_or_else(Span::default, |(comp, _)| comp.span);
        let message = format!("{message}, and a part of another page has no address of its own");
        let wrong = Diagnostic::error("export.service", at, message);
        found.push(wrong.note(way));
    }
    found
}

/// Names in `index.d.ts` that mean something of the browser or of TypeScript.
const TAKEN: [&str; 15] = [
    "AddEventListenerOptions",
    "CustomEvent",
    "Event",
    "EventListenerOptions",
    "EventListenerOrEventListenerObject",
    "HTMLElement",
    "HTMLElementEventMap",
    "HTMLElementTagNameMap",
    "Map",
    "Object",
    "Omit",
    "ReadonlyMap",
    "ReadonlySet",
    "Set",
    "Uint8Array",
];

/// Writes `index.d.ts`.
struct Types<'p> {
    program: &'p Program,
    names: HashMap<TyId, String>,
    taken: HashSet<String>,
    /// Structs whose interface isn't written yet.
    todo: Vec<TyId>,
    out: String,
    tags: Vec<(String, String)>,
}

impl<'p> Types<'p> {
    fn new(program: &'p Program) -> Self {
        Self {
            program,
            names: HashMap::new(),
            taken: TAKEN.map(str::to_owned).into(),
            todo: Vec::new(),
            out: "// `mosaic build` has written this.\n".to_owned(),
            tags: Vec::new(),
        }
    }

    /// A name that nothing else has.
    fn name(&mut self, wanted: &str) -> String {
        let mut name = wanted.to_owned();
        let mut count = 1;
        while !self.taken.insert(name.clone()) {
            count += 1;
            name = format!("{wanted}{count}");
        }
        name
    }

    fn element(&mut self, comp: &Component, element: &Element) {
        let name = self.name(&capitals(&element.tag));
        let events = self.name(&format!("{name}EventMap"));
        let mut body = String::new();
        for (prop, of) in element.props.iter().zip(&comp.props) {
            let ty = comp.cells[of.cell].ty;
            let _ = write!(
                body,
                "  /** `{}`{} */\n  ",
                print::ty(self.program, ty),
                self.unit(ty)
            );
            let _ = match &*prop.field {
                // It is the one that every element has.
                "title" => writeln!(body, "title: string;"),
                field => {
                    let may = if prop.is_needed { "" } else { "?" };
                    writeln!(body, "{field}{may}: {};", self.of(ty))
                }
            };
        }
        for (what, options) in [
            ("add", "AddEventListenerOptions"),
            ("remove", "EventListenerOptions"),
        ] {
            let _ = writeln!(
                body,
                "  {what}EventListener<K extends keyof {events}>(type: K, listener: (this: {name}, event: {events}[K]) => void, options?: boolean | {options}): void;\n  \
                 {what}EventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | {options}): void;"
            );
        }
        let _ = write!(
            self.out,
            "\n/** `<{}>` */\nexport interface {name} extends HTMLElement {{\n{body}}}\n",
            element.tag
        );
        let own = element.events.iter().map(|event| format!("\"{event}\" | "));
        let _ = write!(
            self.out,
            "\nexport interface {events} extends Omit<HTMLElementEventMap, {}\"error\"> {{\n",
            own.collect::<String>()
        );
        for (sent, event) in element.events.iter().zip(&comp.events) {
            let detail = match &event.params[..] {
                [] => "null".to_owned(),
                [(_, ty)] => self.of(*ty),
                params => {
                    let params = params
                        .iter()
                        .map(|(name, ty)| self.member(name.as_str(), *ty));
                    format!("{{ {} }}", params.collect::<Vec<_>>().join(" "))
                }
            };
            let _ = writeln!(self.out, "  \"{sent}\": CustomEvent<{detail}>;");
        }
        self.out.push_str("  /** The program has stopped, and what is shown stays as it is. */\n  error: CustomEvent<{ code: string; message: string }>;\n}\n");
        self.tags.push((element.tag.clone(), name));
    }

    /// `name: string;` in an object.
    fn member(&mut self, name: &str, ty: TyId) -> String {
        let is_optional = matches!(
            self.program.types.get(base(self.program, ty)),
            Ty::Optional(_)
        );
        let may = if is_optional { "?" } else { "" };
        let is_plain = name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let name = if is_plain {
            name.to_owned()
        } else {
            format!("\"{name}\"")
        };
        format!("{name}{may}: {};", self.of(ty))
    }

    /// What a number means that isn't just a number.
    fn unit(&self, ty: TyId) -> &'static str {
        match self.program.types.get(base(self.program, ty)) {
            Ty::Optional(of) => self.unit(*of),
            Ty::Color => ", as `0xRRGGBBAA`",
            Ty::Dim(Dim::Duration) => ", in milliseconds",
            Ty::Dim(Dim::Ratio) => ": 0.5 is 50%",
            Ty::Dim(Dim::Bytes) => ", in bytes",
            _ => "",
        }
    }

    /// The type of the values that cross.
    fn of(&mut self, ty: TyId) -> String {
        let program = self.program;
        let ty = base(program, ty);
        let is_byte = |ty: TyId| {
            let of = program.types.get(base(program, ty));
            matches!(of, Ty::Int(of) if of.name() == "uint8")
        };
        match program.types.get(ty) {
            Ty::Bool => "boolean".to_owned(),
            Ty::Str | Ty::Char => "string".to_owned(),
            Ty::Int(of) if of.bits() == 64 => "bigint".to_owned(),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Color => "number".to_owned(),
            Ty::Optional(of) => format!("{} | null", self.of(*of)),
            Ty::List(of) if is_byte(*of) => "Uint8Array".to_owned(),
            Ty::List(of) => {
                let item = self.of(*of);
                match item.contains(' ') {
                    true => format!("readonly ({item})[]"),
                    false => format!("readonly {item}[]"),
                }
            }
            Ty::Set(of) => format!("ReadonlySet<{}>", self.of(*of)),
            Ty::Map(key, of) => format!("ReadonlyMap<{}, {}>", self.of(*key), self.of(*of)),
            Ty::Tuple(parts) => {
                let parts: Vec<_> = parts.iter().map(|part| self.of(*part)).collect();
                format!("readonly [{}]", parts.join(", "))
            }
            Ty::Enum(id, _) => {
                let cases = program.enums[*id].cases.iter();
                let cases: Vec<_> = cases.map(|case| format!("\"{}\"", case.name)).collect();
                cases.join(" | ")
            }
            Ty::Struct(id, _) => {
                if let Some(name) = self.names.get(&ty) {
                    return name.clone();
                }
                // `Pair<time.Date>` is `PairDate`.
                let is_part = |c: char| c.is_alphanumeric() || c == '.' || c == '_';
                let of = program.structs[*id].name.as_str();
                let words = of.split(|c| !is_part(c)).filter(|word| !word.is_empty());
                let wanted: String = words.map(|word| capitals(&dashed(last(word)))).collect();
                let name = self.name(&wanted);
                self.names.insert(ty, name.clone());
                self.todo.push(ty);
                name
            }
            _ => unreachable!("such a type can't cross, which was said before"),
        }
    }

    fn finish(mut self) -> String {
        while let Some(ty) = self.todo.pop() {
            let program = self.program;
            let Ty::Struct(id, _) = program.types.get(ty) else {
                unreachable!("only structs have an interface");
            };
            let of = &program.structs[*id];
            let mut body = String::new();
            for field in &of.fields {
                let member = self.member(field.name.as_str(), field.ty);
                let _ = writeln!(body, "  readonly {member}");
            }
            let name = &self.names[&ty];
            let _ = write!(self.out, "\nexport interface {name} {{\n{body}}}\n");
        }
        self.out
            .push_str("\ndeclare global {\n  interface HTMLElementTagNameMap {\n");
        for (tag, name) in &self.tags {
            let _ = writeln!(self.out, "    \"{tag}\": {name};");
        }
        self.out.push_str("  }\n}\n");
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::{dashed, field, is_of_elements, package_name};

    #[test]
    fn names_in_a_page() {
        let all = [
            "TrackRow",
            "App",
            "URLField",
            "HTTPServerView",
            "Row2",
            "is_new",
            "_x",
        ];
        let wanted = [
            "track-row",
            "app",
            "url-field",
            "http-server-view",
            "row2",
            "is-new",
            "x",
        ];
        assert_eq!(all.map(dashed), wanted);
        assert_eq!(field("is-new"), "isNew");
        assert_eq!(field("title"), "title");
        let all = ["books", "my_music", "3D tools", "Äpfel", "音"];
        let wanted = ["books", "my-music", "lib-3-d-tools", "pfel", "lib"];
        assert_eq!(all.map(package_name), wanted);
    }

    #[test]
    fn names_of_elements() {
        for name in ["id", "className", "ariaLabel", "onclick", "focus", "class"] {
            assert!(is_of_elements(name), "{name}");
        }
        for name in [
            "title", "online", "only", "area", "value", "ariadne", "kind",
        ] {
            assert!(!is_of_elements(name), "{name}");
        }
    }
}
