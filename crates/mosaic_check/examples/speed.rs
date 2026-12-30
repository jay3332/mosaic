//! How long checking takes: a whole package from scratch, once more after a small change, and only the changed file, as an editor
//! asks for it after each letter.
//!
//! `cargo run --release -p mosaic_check --example speed -- [components] [components per file] [rounds]`

use std::fmt::Write;
use std::time::{Duration, Instant};

use mosaic_check::{Look, Project, check, look};

/// A file with a few types, functions and components, which use those of other files too.
fn file(number: usize, files: usize, components: usize) -> String {
    let mut out = String::new();
    let other = (number + 7) % files;
    // Without the second condition, the components would be in each other in a circle.
    let uses_other = other != number && !number.is_multiple_of(16);
    if uses_other {
        let _ = writeln!(
            out,
            "import part_{other}.{{Item{other}, total_{other}, Row{other}x0}}"
        );
    }
    out += "import std.ui.{Button}\n\n";
    let _ = write!(
        out,
        r#"/// Something that is shown in a list.
export struct Item{number} {{
  id: int
  title: string
  price: float = 1.5
  tags: List<string> = []
}}

export enum Phase{number} {{
  case idle
  case loading(started: int)
  case failed(reason: string)
  case ready(items: List<Item{number}>)
}}

/// What all of them cost.
export func total_{number}(items: List<Item{number}>, tax: float = 0.2) -> float {{
  var sum = 0.0
  for item in items {{
    if item.price <= 0 {{ continue }}
    sum += item.price * (1 + tax)
  }}
  return sum
}}

func titles_{number}(items: List<Item{number}>, query: string) -> List<string> =
  items.filter(i => i.title.contains(query) && i.tags.count < 5).map(i => i.title.trim())
"#
    );
    for i in 0..components {
        let name = format!("Row{number}x{i}");
        let _ = write!(
            out,
            r#"
/// A row that can be opened.
export component {name} {{
  property item: Item{number} = Item{number}(id: {i}, title: "Row {i}")
  property compact: bool = false
  event pick?(id: int)
  state open = false
  state count = {i}
  state phase: Phase{number} = .idle
  computed label = if open {{ "Close ${{item.title}}" }} else {{ item.title }}
  computed names = titles_{number}([item, item.with(title: "More")], label)

  func toggle() {{
    open = !open
    count += if open {{ 1 }} else {{ 2 }}
    phase = if count > 10 {{ .failed("too many: $count") }} else {{ .ready([item]) }}
  }}

  Column(gap: space.sm, pad: space.md, background: color.surface) {{
    Row(gap: space.xs, align: .center) {{
      Icon(if open {{ .chevron_down }} else {{ .chevron_right }})
      Text(label, color: color.text, max_lines: if compact {{ 1 }} else {{ 3 }})
      Spacer()
      Button(on click => toggle()) {{ "Toggle $count" }}
    }}
    if open {{
      for (at, name) in names.enumerated() key name {{
        Text("$at: $name", color: color.text_muted)
      }}
    }}
    match phase {{
      case idle => Text("Nothing yet")
      case loading(started) => Text("Since $started")
      case failed(reason) => Text(reason, color: color.danger)
      case ready(items) {{
        Text("${{items.count}} for ${{total_{number}(items)}}")
      }}
    }}
"#
        );
        if i > 0 {
            let _ = writeln!(
                out,
                "    Row{number}x{}(item: item, on pick(id) => pick(id))",
                i - 1
            );
        } else if uses_other {
            let _ = writeln!(
                out,
                "    Row{other}x0(item: Item{other}(id: 1, title: label))\n    Text(\"${{total_{other}([])}}\")"
            );
        }
        out.push_str("  }\n}\n");
    }
    out
}

fn main() {
    let mut numbers = std::env::args()
        .skip(1)
        .map(|a| a.parse::<usize>().unwrap());
    let components = numbers.next().unwrap_or(1000);
    let each = numbers.next().unwrap_or(4);
    let rounds = numbers.next().unwrap_or(5);
    let count = components.div_ceil(each);
    let files: Vec<(String, String)> = (0..count)
        .map(|i| (format!("part_{i}.mos"), file(i, count, each)))
        .collect();
    let lines: usize = files.iter().map(|(_, text)| text.lines().count()).sum();
    println!("{components} components in {count} files, {lines} lines");

    let start = Instant::now();
    let mut project = Project::new();
    println!("the library is parsed in {:?}", start.elapsed());
    let package = project.add_package("speed", "src/");
    let ids = files.iter();
    let ids: Vec<_> = ids
        .map(|(path, _)| project.add_file(package, path, ""))
        .collect();
    let mut best = Duration::MAX;
    for round in 0..rounds {
        let start = Instant::now();
        for ((_, text), id) in files.iter().zip(&ids) {
            project.set_file(*id, format!("{text}\n// {round}\n"));
        }
        project.parse_all();
        let parsed = start.elapsed();
        let checked = check(&project);
        let all = start.elapsed();
        let mut own = checked.diagnostics.iter();
        if let Some(first) = own.find(|d| d.is_error() || !project.is_std(d.span.file)) {
            let shown = mosaic_base::render::text(project.sources(), first, false);
            panic!("{} problems, first {shown}", checked.diagnostics.len());
        }
        println!("from scratch: {all:?}, of which reading takes {parsed:?}");
        best = best.min(all);
    }
    let rate = lines as f64 / best.as_secs_f64();
    println!("{rate:.0} lines in a second");

    let (_, text) = &files[count / 2];
    let mut best = Duration::MAX;
    for round in 0..rounds {
        let text = text.replacen("too many: ", &format!("too many {round}: "), 1);
        let start = Instant::now();
        project.set_file(ids[count / 2], text);
        let checked = check(&project);
        best = best.min(start.elapsed());
        assert!(
            checked
                .diagnostics
                .iter()
                .all(|d| project.is_std(d.span.file))
        );
    }
    println!("after a small change: {best:?}");

    let changed = [ids[count / 2]];
    let only = Look {
        files: Some(&changed),
        ..Look::default()
    };
    let mut best = Duration::MAX;
    for round in 0..rounds * 10 {
        let text = text.replacen("too many: ", &format!("too many {round}: "), 1);
        let start = Instant::now();
        project.set_file(changed[0], text);
        let looked = look(&project, &only).expect("nothing stops it");
        best = best.min(start.elapsed());
        let mut found = looked.checked.diagnostics.iter();
        assert!(!found.any(|d| d.is_error()));
    }
    println!("looking at the file after a small change: {best:?}");
}
