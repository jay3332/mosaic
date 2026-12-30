//! The work for a page grows with the program, and not faster. It is counted in allocations, so that nothing depends on a clock or on what else a
//! computer does: whoever goes through everything again for each view also makes something each time.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fmt::Write;

use mosaic_check::{Project, check, imports_for, start};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

/// Counts what each thread allocates.
struct Counting;

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

// SAFETY: Everything is passed on to the allocator of the system. Counting doesn't allocate, as the number is a constant at the start and needs no
// destructor.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.set(COUNT.get() + 1);
        // SAFETY: The caller promises what `System` needs.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: The caller promises what `System` needs, and `at` came from it.
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        COUNT.set(COUNT.get() + 1);
        // SAFETY: The caller promises what `System` needs, and `at` came from it.
        unsafe { System.realloc(at, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How often something allocates.
pub fn work<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = COUNT.get();
    let made = f();
    (made, COUNT.get() - before)
}

/// Components that share others, with scrolls in scrolls, percentages, lists, slots, and calls that add something to roots.
fn shared(n: usize) -> String {
    let mut text = String::from(
        "component Card {
          property title: string
          property children: View
          Column(pad: raw 8px, background: color.surface, when hovered { set background = color.hover }) {
            Text(title, font: font.label)
            Scroll(max_height: 200px) { children }
          }
        }
        component Main {
          Scroll(width: .fill, height: .fill) {\n",
    );
    (0..n).for_each(|i| writeln!(text, "Screen{i}(names: [\"a\", \"b\"])").expect("a text"));
    text.push_str("}\n}\n");
    for i in 0..n {
        let (width, gap) = (i % 90, i % 7);
        write!(
            text,
            "component Screen{i} {{
              property names: List<string>
              state on = false
              Column(gap: raw {gap}px) {{
                Card(title: \"One {i}\", width: {width}px) {{ Text(\"in {i}\") }}
                Card(title: \"Two {i}\") {{ Row {{ Box(width: 10%, height: 50%)  Text(\"b\", width: {width}px) }} }}
                Box {{
                  if on {{ Scroll(axis: .horizontal) {{ Card(title: \"Three {i}\") {{ Text(\"c\") }} }} }}
                  Text(\"over\", opacity: 50%)
                }}
                for name in names key name {{ Row(clip: true) {{ Text(name)  Button(\"Go\", on click => on = !on) }} }}
              }}
            }}\n"
        )
        .expect("a text");
    }
    text
}

/// One component whose root is one of all others, each of which can be itself again further inside.
fn choice(n: usize) -> String {
    let mut text = String::from(
        "component Main {
          state at = 0
          Column(on click => at += 1) { Pages(at: at, width: 100px) }
        }
        component Pages {
          property at: int
          match at {\n",
    );
    (0..n).for_each(|i| writeln!(text, "case {i} => Page{i}(at: at)").expect("a text"));
    text.push_str("case _ => Text(\"none\")\n}\n}\n");
    for i in 0..n {
        write!(
            text,
            "component Page{i} {{
              property at: int
              Column(gap: raw {}px) {{
                Text(\"${{at}}\")
                Scroll {{ if at > {i} {{ Row {{ Page{i}(at: at - 1, height: 50%) }} }} }}
              }}
            }}\n",
            i % 9
        )
        .expect("a text");
    }
    text
}

/// Components that use their own width, a service of their own, and a type of their own.
fn apart(n: usize) -> String {
    let mut text = String::from("component Main {\nColumn(width: 800px, align: .stretch) {\n");
    (0..n).for_each(|i| writeln!(text, "Own{i}()").expect("a text"));
    text.push_str("}\n}\n");
    for i in 0..n {
        write!(
            text,
            "service serve{i} {{
              state count: int = {i}
              func more() {{ count += 1 }}
            }}
            struct S{i} {{ a: int  b: string }}
            enum E{i} {{ case one  case two(S{i}) }}
            func f{i}(e: E{i}) -> int = match e {{ case one => {i}  case two(s) => s.a }}
            component Own{i} {{
              consume serve{i}
              Column(width: .fill) {{
                if self.width < {}px {{ Text(\"small\") }} else {{ Text(\"wide\") }}
                Text(\"${{serve{i}.count}}\", on click => serve{i}.more())
                Text(\"${{f{i}(E{i}.two(S{i}(a: serve{i}.count, b: \"\")))}}\")
              }}
            }}\n",
            300 + i
        )
        .expect("a text");
    }
    text
}

/// One component with a slot in its root, which many calls make something else of and fill with something else.
fn filled(n: usize) -> String {
    let mut text = String::from(
        "component Panel {
          property children: View
          Column(pad: raw 8px, background: color.surface, when hovered { set align = .center }) { children }
        }
        component Main {
          Column {\n",
    );
    (0..n).for_each(|i| writeln!(text, "Part{i}()").expect("a text"));
    text.push_str("}\n}\n");
    for i in 0..n {
        write!(
            text,
            "component Part{i} {{
              state on = false
              Panel(width: {}px) {{
                Text(\"a{i}\", fill: on, on click => on = !on)
                Row(gap: raw {}px) {{ Text(\"b\") }}
              }}
            }}\n",
            i % 90,
            i % 5
        )
        .expect("a text");
    }
    text
}

/// A program that shows `Main`, with the imports that it needs.
fn whole(components: &str) -> String {
    let window = "window Main(width: 900px, height: 700px) { Main() }";
    let app = format!("app Growth {{\n title = \"Growth\"\n {window}\n}}");
    format!("{app}\n{components}\n{}", imports_for(components))
}

/// What the steps of a build cost, for each of these levels.
fn steps(components: &str, levels: &[(&'static str, OptLevel)]) -> Vec<(&'static str, u64)> {
    let project = Project::single("app.mos", whole(components));
    let (mut checked, checking) = work(|| check(&project));
    let shown = checked.diagnostics.iter().filter(|found| found.is_error());
    let shown = shown.map(|found| mosaic_base::render::text(project.sources(), found, false));
    let shown: String = shown.take(3).collect();
    assert!(shown.is_empty(), "{shown}");
    start(&project, &mut checked).unwrap_or_else(|found| panic!("{}", found.message));
    let mut out = vec![("check", checking)];
    for &(name, level) in levels {
        let program = mono_with(checked.program.clone(), &MonoOptions::app());
        let passes = OptOptions {
            level,
            ..OptOptions::default()
        };
        let (program, before) = work(|| opt(program.expect("a program that ends"), &passes));
        let options = match level {
            OptLevel::Dev => Options::dev(Entry::App),
            _ => Options::release(Entry::App),
        };
        let (_, generating) = work(|| generate(&program, Some(project.sources()), &options));
        out.extend([(name, before + generating)]);
    }
    out
}

#[test]
fn work_grows_with_the_program() {
    const MORE: usize = 60;
    const BOTH: &[(&str, OptLevel)] = &[("dev", OptLevel::Dev), ("release", OptLevel::Release)];
    for (shape, least, components, levels) in [
        ("shared", MORE, shared as fn(usize) -> String, BOTH),
        ("choice", MORE, choice, BOTH),
        ("apart", MORE, apart, BOTH),
        // A condition of a view names each call that fills it, up to 256 of them for development. Until then every call makes the condition of all others
        // longer. A release names up to 4,096, because it has to be right, and refuses this shape long before.
        ("filled", 260, filled, &BOTH[..1]),
    ] {
        let [once, twice, four] =
            [0, 1, 3].map(|times| steps(&components(least + MORE * times), levels));
        for (((name, once), (_, twice)), (_, four)) in once.into_iter().zip(twice).zip(four) {
            // What is always the same doesn't count: twice as many more have to cost twice as much more.
            let (first, second) = (twice - once, four - twice);
            println!("{shape}, {name}: {once} {twice} {four}");
            assert!(
                second * 10 <= first * 23,
                "{shape}, {name}: {MORE} more components cost {first} allocations, and twice as many {second}"
            );
        }
    }
}
