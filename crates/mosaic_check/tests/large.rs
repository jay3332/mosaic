//! Programs that are large in one way each: long chains, deep nesting, and many of the same. Checking them takes about as long as
//! a program of that size should, and not the square of it or worse.

mod common;

use std::fmt::Write;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use common::{check_all, project};

/// No program here takes longer, even without optimization. Each takes well below a second otherwise.
const LIMIT: Duration = Duration::from_secs(10);

/// Only one program is checked at a time, so that the time of this process is the time of that one.
static ONE: Mutex<()> = Mutex::new(());

/// How long processors have worked for this process. What else the machine does would count in the time on a clock, which is
/// only taken where the system doesn't say it in this way.
fn worked() -> Duration {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    let of_process = || {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        // The name of the program is in parentheses, and can have spaces. Two of the numbers after it are the time in the
        // program and in the system, in hundredths of a second.
        let mut numbers = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
        let mut next = || numbers.next()?.parse::<u64>().ok();
        Some(Duration::from_millis((next()? + next()?) * 10))
    };
    of_process().unwrap_or_else(|| START.elapsed())
}

/// Checks a program without errors. The warnings say that values are written out, which is fine here.
fn soon(name: &str, text: &str) {
    let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let start = worked();
    let checked = check_all(&project(text));
    let took = worked() - start;
    drop(one);
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .collect();
    assert!(errors.is_empty(), "{name}: {:?}", errors[0]);
    assert!(took < LIMIT, "{name} took {took:?}");
}

/// The same with a number in it, again and again.
fn many(count: usize, each: impl Fn(usize) -> String) -> String {
    (0..count).map(each).collect()
}

#[test]
fn templates() {
    let mut chain =
        "template T0 for Box { set pad = space.sm }\nimport std.ui.{Base}\n".to_string();
    for i in 1..1000 {
        let _ = writeln!(
            chain,
            "template T{i} for Box {{ use T{}; set opacity = {}%; when hovered {{ set pad = space.md }} }}",
            i - 1,
            i % 100
        );
    }
    chain += "component Page { Box(use T999) { \"a\" } }";
    soon("a chain of templates", &chain);

    // Written out, this would be 2²⁹ rules.
    let mut twice =
        "template T0 for Box { set pad = space.sm }\nimport std.ui.{Base}\n".to_string();
    for i in 1..30 {
        let before = i - 1;
        let _ = writeln!(
            twice,
            "template T{i} for Box {{ use T{before}; when hovered {{ use T{before} }} }}"
        );
    }
    twice += "component Page { Box(use T29) { \"a\" } }";
    soon("templates that use another one twice", &twice);

    let uses = many(3000, |i| {
        format!("  Box(use T({}px)) {{ \"a\" }}\n", i % 50)
    });
    let text = format!(
        "template T(a: px, b: Color = color.accent) for Box {{ set pad = a; set background = b; when hovered {{ set opacity = 50% }} }}\ncomponent Page {{ Column {{\n{uses}}} }}\nimport std.ui.{{Base}}"
    );
    soon("one template in many places", &text);
}

#[test]
fn types() {
    let chain = many(3000, |i| {
        let next = i + 1;
        format!("struct S{i} {{ a: S{next}, b: S{next}, c: Two<S{next}, S{next}> }}\n")
    });
    let end = "struct S3000 { a: int }\nstruct Two<A, B> { a: A, b: B }\n";
    soon("types that contain each other", &(chain + end));

    let ring = many(3000, |i| {
        format!("struct S{i} {{ a: S{0}, b: S{0} }}\n", (i + 1) % 3000)
    });
    let checked = check_all(&project(&ring));
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["type.infinite"], "one circle is one mistake");
}

#[test]
fn themes() {
    let tokens = many(2000, |i| {
        format!("  c{} = color.c{i}.lighter(0.0001)\n", i + 1)
    });
    let text = format!(
        "theme Big {{ color {{ c0 = #112233\n{tokens}}} }}\napp A {{ theme = Big; window Main {{ Box(background: color.c2000) {{ \"a\" }} }} }}"
    );
    soon("tokens that need each other", &text);

    let chain = many(200, |i| {
        format!(
            "theme E{}: E{i} {{ look {{ hue = {i}.0 }} color {{ mine{i} = color.accent.lighter(0.01) }} }}\n",
            i + 1
        )
    });
    let text = format!(
        "theme E0: Base {{ look {{ hue = 10.0 }} }}\n{chain}app A {{ theme = E200; window Main {{ Text(\"a\") }} }}\nimport std.ui.{{Base}}"
    );
    soon("themes that extend each other", &text);

    let themes = many(300, |i| {
        format!("theme F{i}: Base {{ look {{ hue = {i}.0 }} }}\n")
    });
    let uses = many(300, |i| format!("  Box(theme: F{i}) {{ \"a\" }}\n"));
    let text = format!("{themes}component Page {{ Column {{\n{uses}}} }}\nimport std.ui.{{Base}}");
    soon("many themes", &text);
}

#[test]
fn rules() {
    let open = many(200, |i| format!("when n > {i} {{ set pad = {}px; ", i % 50));
    let text = format!(
        "component Page {{ state n = 0; Box({open}set opacity = 50%{}) {{ \"a\" }} }}",
        " }".repeat(200)
    );
    soon("rules inside of rules", &text);

    let rules = many(600, |i| {
        format!("  when n > {i} && hovered {{ set pad = {}px }},\n", i % 50)
    });
    let text = format!("component Page {{ state n = 0; Box(\n{rules}) {{ \"a\" }} }}");
    soon("many rules for a view", &text);
}

#[test]
fn apps_and_tests() {
    let routes = many(2000, |i| {
        format!("  route \"/r{i}/:id/x\" => Page(id: route.id)\n")
    });
    let text = format!(
        "app A {{\n{routes}  window Main {{ Router() }}\n}}\ncomponent Page {{ property id: string; Text(id) }}"
    );
    soon("many routes", &text);

    let tests = many(2000, |i| {
        format!(
            "test \"t{i}\" {{ let v = render P(); v.find(.button).click(); expect v.text == \"add {i}\" }}\n"
        )
    });
    let text = format!(
        "component P {{ state n = 0; Button(\"add $n\", on click => n += 1) }}\n{tests}import std.ui.{{Button}}"
    );
    soon("many tests", &text);
}

#[test]
fn kernels_and_libraries() {
    let kernels = many(500, |i| {
        format!(
            "kernel k{i}(a: uint8, b: uint8) -> uint8 {{ reference = uint8.clamped(int(a) + int(b) + {i}); impl portable = uint8.clamped(int(b) + int(a) + {i}); verify exhaustive }}\n"
        )
    });
    soon("many kernels", &kernels);

    let funcs = many(3000, |i| {
        format!("  pure func f{i}(a: string, b: int) -> string\n")
    });
    let text = format!(
        "extern js \"x\" version \"1.0.0\" {{\n{funcs}}}\ncomponent P {{ Text(f0(\"a\", 1)) }}"
    );
    soon("many functions of a library", &text);
}

#[test]
fn specs_and_states() {
    let facts = many(500, |i| {
        format!(
            "  assert forall a, b in self.children where b.index == a.index + 1 {{ a.right <= b.left + {i}px }}\n"
        )
    });
    let text = format!("component P {{ Row {{ Text(\"a\"); Text(\"b\") }}\n spec {{\n{facts}}} }}");
    soon("many facts", &text);

    let states = many(300, |i| format!("  state s{i}: S = .a\n"));
    let buttons = many(300, |i| {
        format!("    Button(\"${{s{i} == .a}}\", on click => s{i} = .b)\n")
    });
    let text = format!(
        "enum S {{ case a; case b; case c }}\ncomponent P {{\n{states}; Column {{\n{buttons}  }}\n}}\nimport std.ui.{{Button}}"
    );
    soon("many states", &text);
}

#[test]
fn components_with_two_ways_to_the_next() {
    // There are 2⁴⁰ ways from the first one to the last one.
    let chain = |end: &str| {
        let steps = many(40, |i| {
            let next = i + 1;
            format!(
                "component C{i} {{ property a: bool = false; if a {{ C{next}() }} else {{ C{next}() }} }}\n"
            )
        });
        format!(
            "{steps}component C40 {{ {end} }}\ncomponent Page {{ Row {{ C0(width: 100px); C0() }} }}\nimport std.ui.{{Base, Button}}"
        )
    };
    let sized = chain("Column(width: .fill, min_width: 0px, pad: self.width * 10%) { \"a\" }");
    soon("components that use their width", &sized);
    let labeled = chain("Button(on click => print(\"a\")) { \"a\" }");
    soon("components that show a button", &labeled);
    let stated = chain("state n = 0; Button(\"$n\", on click => n += 1)");
    let page = "component Page { property all: List<int>; Column { for x in all key x { C0() } } }";
    let stated = stated.replace("component Page { Row { C0(width: 100px); C0() } }", page);
    soon("components with a state in a loop", &stated);
}

#[test]
fn views_that_are_shown_twice() {
    let start = "service store { func save() }
service Kept for store { func save() { } }
component Save { consume store; Button(\"Save\", on click => store.save()) }
component Both { property a: View; property b: View = a; Column { a; b } }
app Main { provide store = Kept(); window Main { Page() } }
import std.ui.{Button}";
    // Each of these shows Save 2⁴⁰ times.
    let nested = format!("{}Save(){}", "Both(a: ".repeat(40), ")".repeat(40));
    let nested = format!("{start}\ncomponent Page {{ {nested} }}");
    soon("views in two places of a component", &nested);
    let funcs = many(40, |i| {
        let next = i + 1;
        format!("func f{i}(v: View) -> View = Column {{ f{next}(v); f{next}(Card {{ v }}) }}\n")
    });
    let last = "func f40(v: View) -> View = Column { v }\ncomponent Page { f0(Save()) }";
    let card = "component Card { property children: View; Column { children } }";
    soon(
        "views in two calls",
        &format!("{start}\n{card}\n{funcs}{last}"),
    );
}

#[test]
fn components_in_a_chain() {
    // What each of them is gets known by the last one.
    let chain = many(1000, |i| format!("component C{i} {{ C{}() }}\n", i + 1));
    let texts = "component C1000 { \"a\" }\ncomponent Page { C0() }";
    soon("components that show a text", &format!("{chain}{texts}"));
    let things = "component C1000 { Mesh(.sphere(1)) }\ncomponent Page { Scene3D(\"A ball\") { C0() } }\nimport std.scene3d.{Mesh, Scene3D}";
    let import = "import std.scene3d.{Mesh, Scene3D}\n";
    let things = format!("{import}{chain}{things}");
    soon("components that show a thing in space", &things);
}
