use mosaic_base::json::Json;

use super::*;
use crate::answer::{Answer, Exit};
use crate::style::Style;

const APP: &str = "\
app Shop {
  title = \"Shop\"
  window Main { Shelf() }
}
component Shelf {
  state count = 0
  Column(gap: 8px, pad: 16px) {
    Heading(\"Pears\")
    Image(asset(\"pear.png\"), label: \"A pear\", size: 40px)
    Button(\"Add\", on click => count += 1)
    Text(\"$count\", id: \"count\")
  }
}
test \"one more\" {
  let shop = render Shelf()
  shop.find(.button, \"Add\").click()
  expect shop.by_id(\"count\").text == \"1\"
}
import std.ui.{Button, Heading}
";

/// A program of this file, which gets the imports that it lacks.
fn open(main: &str) -> Workspace {
    let main = format!("{main}\n{}", mosaic_check::imports_for(main));
    let mut workspace = Workspace::in_memory("shop");
    workspace.set_modules(&[("main.mos", &main)]);
    workspace
}

fn outcome(audit: &Audit<'_>, number: &str) -> Outcome {
    let row = audit.rows.iter().find(|row| row.criterion.number == number);
    row.unwrap().outcome
}

/// The answer to a question, written into the page.
fn answered(page: &str, number: &str, answer: &str) -> String {
    let (before, after) = page.split_once(&format!("### {number} ")).unwrap();
    let after = after.replacen("Answer:", &format!("Answer: {answer}"), 1);
    format!("{before}### {number} {after}")
}

#[test]
fn each_criterion_has_a_line() {
    let main = APP.replace(
        "    Image(asset(\"pear.png\"), label: \"A pear\", size: 40px)\n",
        "",
    );
    let workspace = open(&main);
    let first = audit(&workspace, "", false).unwrap();
    assert_eq!((first.rows.len(), first.states), (55, 2));
    assert_eq!(first.not_tried, Vec::<String>::new());
    let of = |number| outcome(&first, number);
    assert_eq!(of("1.1.1"), Outcome::Absent);
    assert_eq!(of("1.4.3"), Outcome::Held);
    assert_eq!(of("2.1.1"), Outcome::Held);
    assert_eq!(of("2.4.2"), Outcome::Open);
    assert_eq!(of("2.5.2"), Outcome::Held);
    assert_eq!(first.exit(), Exit::Fine);
    assert_eq!(audit(&workspace, "", true).unwrap().exit(), Exit::Problem);
    assert!(is_ours(&first.page()));
}

#[test]
fn answers_count_until_something_changes() {
    let main = APP.replace("Image(asset(\"pear.png\")", "Icon(.star");
    let workspace = open(&main);
    let page = audit(&workspace, "", false).unwrap().page();
    let page = answered(
        &page,
        "1.1.1",
        "yes, Ada Lovelace, 2027-01-31\nThe star is decoration.",
    );
    let page = answered(&page, "2.4.2", "no, Ada Lovelace, 2027-01-31");
    let page = answered(&page, "2.4.6", "I think so");
    // Files that are older have other words for the parts.
    let page = page.replace("## Passed", "## Held");
    let next = audit(&workspace, &page, false).unwrap();
    assert_eq!(outcome(&next, "1.1.1"), Outcome::Held);
    assert_eq!(outcome(&next, "2.4.2"), Outcome::Broken);
    assert_eq!(outcome(&next, "2.4.6"), Outcome::Open);
    assert_eq!(next.exit(), Exit::Problem);
    // They stay in the file, with everything that belongs to them.
    let again = next.page();
    assert!(again.contains("Answer: yes, Ada Lovelace, 2027-01-31\nThe star is decoration.\n"));
    assert!(again.contains("Answer: I think so\n"));
    assert_eq!(audit(&workspace, &again, false).unwrap().page(), again);
    // White space means nothing, and other code does.
    let spaced = open(&main.replace("Heading(\"Pears\")", "Heading( \"Pears\" )"));
    assert_eq!(
        outcome(&audit(&spaced, &again, false).unwrap(), "1.1.1"),
        Outcome::Held
    );
    let changed = open(&main.replace("A pear", "An apple"));
    let page = audit(&changed, &again, false).unwrap().page();
    let old = "> Before the last change: yes, Ada Lovelace, 2027-01-31\n> The star is decoration.\n\nAnswer:\n";
    assert!(page.contains(old), "{page}");
    // The old answer is there until somebody gives a new one.
    let next = audit(&changed, &page, false).unwrap();
    assert_eq!(outcome(&next, "1.1.1"), Outcome::Open);
    assert_eq!(next.page(), page);
    let page = answered(&page, "1.1.1", "yes, Ada Lovelace, 2027-02-01");
    let next = audit(&changed, &page, false).unwrap();
    assert_eq!(outcome(&next, "1.1.1"), Outcome::Held);
    assert!(!next.page().contains("The star is decoration."));
}

#[test]
fn all_lines_of_an_answer_stay() {
    let workspace = open(&APP.replace("Image(asset(\"pear.png\")", "Icon(.star"));
    let page = audit(&workspace, "", false).unwrap().page();
    let answer = "yes, Ada Lovelace, 2027-01-31\n# Pages\n#3 is the ticket.\n\n## 2.5 hours\n- all of them\n<!-- to do: the next one -->\n> as agreed";
    let page = answered(&page, "2.4.2", answer);
    let next = audit(&workspace, &page, false).unwrap();
    assert_eq!(outcome(&next, "2.4.2"), Outcome::Held);
    let again = next.page();
    assert!(again.contains(&format!("Answer: {answer}\n")), "{again}");
    assert_eq!(audit(&workspace, &again, false).unwrap().page(), again);
}

#[test]
fn every_link_is_asked_about() {
    let links = "\
export component App {
  Column(pad: 16px) {
    Link(\"Pears\", href: \"https://ana.example/pears\")
    Text(\"here\", href: \"https://ana.example\")
    Button(\"More\", href: \"https://ana.example/more\")
  }
}
import std.ui.{Button, Link}
";
    let workspace = open(links);
    let audit = audit(&workspace, "", false).unwrap();
    let mut rows = audit.rows.iter();
    let row = rows.find(|row| row.criterion.number == "2.4.4").unwrap();
    let places = &row.question.as_ref().expect("a question").places;
    let lines = places.iter().map(|at| audit.at(*at));
    let lines: Vec<String> = lines.collect();
    assert_eq!(lines, ["main.mos:3:5", "main.mos:4:18", "main.mos:5:20"]);
}

/// Keys of one letter are asked about wherever a program has shortcuts, also as commands.
#[test]
fn letters_of_commands_are_asked_about() {
    let asked = |views: &str| {
        let main = format!(
            "component App {{\n  let add = Command(\"Add\", keys: Shortcut.types(\"a\"), run: () => print(\"add\"))\n  {views}\n}}\n"
        );
        let workspace = open(&main);
        outcome(&audit(&workspace, "", false).unwrap(), "2.1.4")
    };
    assert_eq!(asked("Text(add.title)"), Outcome::Held);
    assert_eq!(asked("Button(command: add)"), Outcome::Open);
    assert_eq!(asked("Column(commands: [add]) { \"a\" }"), Outcome::Open);
}

#[test]
fn what_is_wrong_says_where() {
    let faint = "\
export component App {
  Column {
    Text(\"Hello\", color: #dddddd, background: #ffffff)
    @allow(access.contrast, \"The logo\")
    Text(\"Shop\", color: #dddddd, background: #ffffff)
  }
}
";
    let workspace = open(faint);
    let audit = audit(&workspace, "", false).unwrap();
    assert_eq!(outcome(&audit, "1.4.3"), Outcome::Broken);
    let row = audit
        .rows
        .iter()
        .find(|row| row.criterion.number == "1.4.3");
    assert_eq!(row.unwrap().findings.len(), 1);
    assert_eq!(audit.exceptions.len(), 1);
    let text = audit.text(Style::default());
    assert!(
        text.contains("1.4.3 Contrast (Minimum), level AA, 1 place\n  main.mos:3:"),
        "{text}"
    );
    assert!(audit.page().contains("`access.contrast`, The logo\n"));
    assert_eq!(audit.exit(), Exit::Problem);
}

/// The findings about a criterion for an app that shows this.
fn findings(number: &str, views: &str) -> Vec<String> {
    let main =
        format!("app Tried {{ window Main {{ Main() }} }}\ncomponent Main {{\n{views}\n}}\n");
    findings_in(&main, number)
}

fn findings_in(main: &str, number: &str) -> Vec<String> {
    let workspace = open(main);
    let audit = audit(&workspace, "", false).unwrap();
    assert_eq!(audit.not_tried, Vec::<String>::new());
    let row = audit.rows.iter().find(|row| row.criterion.number == number);
    let found = row.unwrap().findings.iter();
    found.map(|finding| finding.message.clone()).collect()
}

#[track_caller]
fn none(found: &[String]) {
    assert_eq!(found, Vec::<String>::new());
}

/// Rows that are counted by the space for them, and don't push what is below them out of a lower window.
#[test]
fn rows_may_stand_out_of_a_box_without_a_height() {
    let list = |below: &str| {
        let views = format!(
            "  state rows = 0
  Column(width: .fill, height: .fill) {{
    Column(fill: true, clip: true, on resize(size) => rows = (size.height / font.body.line).floor()) {{
      Column(height: 0px) {{ for i in 0..<rows {{ Text(\"Row $i\") }} }}
      {below}
    }}
    Text(\"The last line\")
  }}"
        );
        findings("1.4.10", &views)
    };
    none(&list(""));
    // Here they are behind something.
    let found = list("Button(on click {}) { \"More\" }");
    assert!(found[0].contains("reaches"), "{found:?}");
}

/// The program draws the text of the field itself, with nothing behind it.
#[test]
fn a_field_behind_its_text_can_be_seen() {
    let field = |background: &str| {
        let views = format!(
            "  state text = \"\"
  Box(width: 300px, height: 40px, border: color.line_strong) {{
    TextInput(label: \"Code\", value: bind text, focus_ring: .clear, on focus {{}}, width: 300px, height: 24px)
    Box(size: .fill, hidden: true{background}) {{ Text(\"What was typed\") }}
  }}"
        );
        findings("2.4.11", &views)
    };
    none(&field(""));
    assert_eq!(field(", background: color.surface").len(), 1);
}

/// A box that only holds others together can lie on a button. It is seen, but no mouse gets to it.
#[test]
fn an_unseen_box_keeps_presses_from_a_button() {
    let tools = |room: &str| {
        format!(
            "  Box(width: .fill, height: .fill, align: .top_start) {{
    Button(offset_x: 200px, offset_y: 20px, on click {{}}) {{ \"Select\" }}
    Column({room}height: 200px) {{ Text(\"Colors\") }}
  }}"
        )
    };
    let (wide, narrow) = (tools("width: 600px, "), tools("width: 100px, "));
    none(&findings("2.4.11", &wide));
    let found = findings("2.5.8", &wide);
    assert!(
        found[0].contains("what line 5 of `main.mos` makes lies in front"),
        "{found:?}"
    );
    none(&findings("2.5.8", &narrow));
}

#[test]
fn a_ring_is_looked_for_where_the_view_is() {
    let button = |by: &str| {
        let views = format!(
            "  Box(width: .fill, height: .fill, align: .top_start) {{
    Button({by}on click {{}}) {{ \"Add\" }}
  }}"
        );
        findings("2.4.7", &views)
    };
    none(&button("offset_x: 40px, offset_y: 40px, "));
    assert_eq!(button("").len(), 1);
}

/// A terminal has no phones, no fingers and one size of letters. Its colors count.
#[test]
fn what_only_runs_in_a_terminal() {
    let tried = |targets: &str| {
        let main = format!(
            "app Tried {{\n  targets {{ {targets} }}\n  window Main {{ Main() }}\n}}
component Main {{
  Column {{
    Box(width: 600px, background: color.surface_sunken) {{ \"Wide\" }}
    Box(size: 16px, label: \"Help\", background: color.accent, on click {{}})
    Text(\"Pale\", color: #dddddd, background: #ffffff)
  }}
}}
"
        );
        let workspace = open(&main);
        let audit = audit(&workspace, "", false).unwrap();
        ["1.4.10", "2.5.8", "1.4.4", "1.4.3"].map(|number| outcome(&audit, number))
    };
    let (broken, held) = (Outcome::Broken, Outcome::Held);
    let cells = [held, held, Outcome::Absent, broken];
    assert_eq!(tried("terminal"), cells);
    assert_eq!(tried("terminal, web"), [broken, broken, held, broken]);
}

/// Whether a button does the same as a drag, a person has to say.
#[test]
fn a_drag_is_a_question_if_there_are_buttons() {
    let day = |more: &str| {
        open(&format!(
            "export component App {{
  state made = 0
  Column(pad: 40px, gap: 16px) {{
    Box(size: 200px, label: \"Day\", role: .group, on drag(d) => made += 1) {{ \"$made events\" }}
    {more}
  }}
}}
"
        ))
    };
    let alone = day("");
    assert_eq!(
        outcome(&audit(&alone, "", false).unwrap(), "2.1.1"),
        Outcome::Broken
    );
    // This button does something else.
    let other = day("Button(on click => print(\"help\")) { \"Help\" }");
    assert_eq!(
        outcome(&audit(&other, "", false).unwrap(), "2.1.1"),
        Outcome::Broken
    );
    let both = day("Button(on click => made += 1) { \"New event\" }");
    let first = audit(&both, "", false).unwrap();
    let row = first
        .rows
        .iter()
        .find(|row| row.criterion.number == "2.1.1");
    let asked = row.unwrap().question.as_ref().expect("a question");
    let places: Vec<String> = asked.places.iter().map(|at| first.at(*at)).collect();
    assert_eq!(places, ["main.mos:4:5"]);
    assert_eq!(outcome(&first, "2.1.1"), Outcome::Open);
    let page = answered(&first.page(), "2.1.1", "yes, Ada Lovelace, 2027-01-31");
    let next = audit(&both, &page, false).unwrap();
    assert_eq!(outcome(&next, "2.1.1"), Outcome::Held);
}

#[test]
fn an_icon_shows_where_a_choice_is() {
    let choice = |inside: &str| {
        let views = format!(
            "  Row(pad: 40px, role: .radio_group, label: \"Line\") {{
    Box(role: .radio, label: \"Thin\", checked: false, size: 32px, align: .center, background: color.surface_sunken, on click {{}}) {{
      {inside}
    }}
  }}"
        );
        findings("1.4.11", &views)
    };
    none(&choice("Icon(.minus)"));
    let found = choice("");
    assert!(found[0].starts_with("The outline of"), "{found:?}");
}

/// The field with the focus goes when the window gets narrow, which is said while new sizes are.
#[test]
fn a_field_that_goes_with_the_space_for_it() {
    let field = |expected: &str| {
        open(&format!(
            "component Main {{
  state name = \"\"
  Column(width: .fill, height: .fill) {{
    if self.width >= 600px {{ TextInput(label: \"Name\", value: bind name) }} else {{ Narrow() }}
  }}
}}
component Narrow {{
  Column(width: .fill) {{ Text(\"${{self.width.floor()}} wide\") }}
}}
test \"a name\" {{
  let view = render Main() at (800px, 400px)
  view.find(.text_field, \"Name\").type(\"Ada\")
  expect view.find(.text_field, \"Name\").value == \"{expected}\"
}}
"
        ))
    };
    let workspace = field("Ada");
    let whole = audit(&workspace, "", false).unwrap();
    assert_eq!(whole.not_tried, Vec::<String>::new());
    // A test that fails is still said.
    let workspace = field("Bob");
    let failed = audit(&workspace, "", false).unwrap();
    assert_eq!(failed.not_tried.len(), 1);
}

/// The test has its own window until its end, so it can press what is only there in a wide one. What it leaves is looked at in a narrow one.
#[test]
fn a_test_that_only_fits_a_wide_window() {
    let workspace = open(
        "\
export component Page {
  state count = 0
  Column(gap: 8px, width: .fill) {
    if self.width > 600px { Button(\"More\", on click => count += 1) }
    Text(\"$count\")
    if self.width < 600px { Text(\"Faint\", opacity: 40%) }
  }
}
test \"counts\" {
  let view = render Page()
  view.find(.button, \"More\").click()
  expect view.text.contains(\"1\")
}
import std.ui.{Button}
",
    );
    let audit = audit(&workspace, "", false).unwrap();
    assert_eq!(audit.not_tried, Vec::<String>::new());
    let row = audit
        .rows
        .iter()
        .find(|row| row.criterion.number == "1.4.3");
    let found = row.unwrap().findings.iter();
    let seen: Vec<_> = found.flat_map(|finding| finding.seen.clone()).collect();
    let after = "the test \"counts\", 320 px wide".to_owned();
    assert!(seen.contains(&after), "{seen:?}");
}

/// It says where, because `mosaic test` has nothing against the test.
#[test]
fn a_program_that_stops_in_a_narrow_window() {
    let workspace = open(
        "\
export component Page {
  state count = 0
  Column(
    gap: 8px,
    width: .fill,
    on resize(size) {
      if size.width < 600px { panic(\"no room\") }
    },
  ) {
    Button(\"More\", on click => count += 1)
    Text(\"$count\")
  }
}
test \"counts\" {
  let view = render Page()
  view.find(.button, \"More\").click()
  expect view.text.contains(\"1\")
}
import std.ui.{Button}
",
    );
    let audit = audit(&workspace, "", false).unwrap();
    // The component stops there too.
    let start = "the test \"counts\", 320 px wide, stops: ";
    let said = |why: &String| why.starts_with(start) && why.contains("no room");
    assert!(audit.not_tried.iter().any(said), "{:?}", audit.not_tried);
}

/// The box has room for two lines, and the text needs three with more space between its letters.
#[test]
fn more_space_between_letters_needs_room() {
    let text = |height: &str| {
        let views = format!(
            "  Column(pad: 20px, align: .start) {{
    Box(width: 180px, {height}: 48px, clip: true) {{ Text(\"Two lines that have just enough room\") }}
  }}"
        );
        findings("1.4.12", &views)
    };
    none(&text("min_height"));
    assert_eq!(text("height").len(), 1);
    // This has too little room without it as well, which the compiler and 1.4.4 say something about.
    let cut = "  Box(width: 80px, height: 20px, clip: true) { Text(\"Much more than fits\") }";
    none(&findings("1.4.12", cut));
    // Nothing that somebody could read is lost: a background, and a text of spaces.
    let background = "  Row(width: 300px, height: 18px, clip: true) {
    Text(\"Pears\", font: font.body.with(size: 16px, line: 18px), background: color.fill)
  }";
    none(&findings("1.4.12", background));
    let spaces = "  Text(\"\\u{a0}\\u{a0}\\u{a0}\", width: 14px, overflow: .clip)";
    none(&findings("1.4.12", spaces));
    // The window grows with what can shrink, and letters without a color are on top of nothing.
    let rows = "  RowGroup {
    ListRow(title: \"Name\", href: \"/name\") { \"Villa Coop\" }
    ListRow(title: \"Eggs\") { Text(\"23\", font: font.label.semibold.numeric) }
  }";
    none(&findings("1.4.12", rows));
    let code = "  state code = \"481\"\n  CodeField(label: \"Code\", value: bind code)";
    none(&findings("1.4.12", code));
}

/// The first needs 185px with more space between its letters, and 213px with more between its words. What comes after the second is further down
/// after a paragraph, and not after a label.
#[test]
fn more_space_between_words_and_paragraphs_needs_room() {
    let font = "font: font.body.with(size: 16px, line: 24px)";
    let letters = |width: u32| {
        let text = format!("Text(\"a b c d e f g h i j k l\", {font})");
        let views = format!("  Box(width: {width}px, height: 24px, clip: true) {{ {text} }}");
        findings("1.4.12", &views)
    };
    none(&letters(220));
    assert_eq!(letters(200).len(), 1);
    let after = |text: &str, height: &str| {
        let views = format!(
            "  Column(width: 300px, {height}, clip: true) {{
    Text(\"{text}\", {font})
    Text(\"Kept\", {font})
  }}"
        );
        findings("1.4.12", &views)
    };
    let paragraph =
        "Pears are ripe in the autumn, and they are kept in a cool room until the winter.";
    assert_eq!(after(paragraph, "height: 110px").len(), 1);
    none(&after(paragraph, "min_height: 110px"));
    none(&after("Pears", "height: 60px"));
    let workspace = open("export component Page { Text(\"Pears\") }\n");
    let audit = audit(&workspace, "", false).unwrap();
    assert_eq!(outcome(&audit, "1.4.12"), Outcome::Held);
}

#[test]
fn what_appears_at_the_pointer_stays_until_escape() {
    let card = |out: &str, dismiss: &str, below: &str| {
        let views = format!(
            "  state shown = false
  Column(gap: 8px, pad: 40px, align: .start) {{
    Box(on hover(over) => {out}) {{
      Text(\"Pears\")
      if shown {{
        Layer(anchor: .below{dismiss}) {{ Box(background: color.surface, pad: 8px) {{ Text(\"Green ones\") }} }}
      }}
    }}
    {below}
  }}"
        );
        findings("1.4.13", &views)
    };
    let (goes, stays) = ("shown = over", "if over { shown = true }");
    let dismiss = ", on dismiss => shown = false";
    let below = "Text(\"Apples\")";
    none(&card(stays, dismiss, below));
    // Whoever sees everything else doesn't have to close it.
    none(&card(stays, "", ""));
    let found = card(stays, "", below);
    assert!(found[0].contains("isn't closed by Escape"), "{found:?}");
    assert!(!found[0].contains("goes away"), "{found:?}");
    let found = card(goes, dismiss, below);
    assert!(found[0].contains("goes away"), "{found:?}");
    assert!(!found[0].contains("Escape"), "{found:?}");
    // What doesn't come again has nothing to do with the pointer.
    let once = findings(
        "1.4.13",
        "  state shown = false
  state was_there = false
  Column(gap: 8px, pad: 40px, align: .start) {
    Box(
      on hover(over) {
        shown = over && !was_there
        if over { was_there = true }
      },
    ) { Text(\"Pears\") }
    if shown { Layer(anchor: .window_bottom) { Text(\"Green ones\") } }
  }",
    );
    none(&once);
}

/// The same for texts that aren't in a layer.
#[test]
fn texts_over_others_at_the_pointer_close_with_escape() {
    let card = |shown: &str| {
        let views = format!(
            "  state over = false
  Column(gap: 8px, pad: 40px, align: .start) {{
    Box(on hover(inside) => over = inside) {{
      Text(\"Pears\")
      {shown}
    }}
    Text(\"Apples\")
  }}"
        );
        findings("1.4.13", &views)
    };
    let bubble = "Box(background: color.surface, pad: 8px) { Text(\"Green ones\") }";
    let found = card(&format!("if over {{ Box(offset_y: 24px) {{ {bubble} }} }}"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("isn't closed by Escape"), "{found:?}");
    none(&card(&format!(
        "Layer(anchor: .below, hover_only: true) {{ {bubble} }}"
    )));
    // Beside the words of the others it hides nothing, however wide their boxes are. What is read out is a message.
    none(&card(
        "Box(width: 300px, height: 1px)
      if over { Text(\"Green ones\", offset_x: 80px) }",
    ));
    none(&card(&format!(
        "if over {{ Box(offset_y: 24px, live: .polite) {{ {bubble} }} }}"
    )));
    // A picture behind everything isn't what they are about.
    none(&findings(
        "1.4.13",
        "  state over = false
  Box {
    Marks(width: 400px, height: 300px)
    Row(gap: 8px, pad: 40px, on hover(inside) => over = inside) {
      Text(\"Pears\")
      if over { Text(\"Green ones\") }
    }
  }
}
draw Marks {
  func paint(canvas: Canvas, size: Size) { canvas.fill_rect(Rect(0px, 0px, size.width, size.height), color.fill) }",
    ));
}

#[test]
fn the_panel_of_a_chart_closes_with_escape() {
    let chart = "  Column(pad: 20px) {
    Chart(label: \"Visitors\", names: [\"Monday\", \"Tuesday\"], series: [Series(\"Visitors\", [120.0, 180.0])])
  }";
    none(&findings("1.4.13", chart));
    // As it was: a panel in the chart, which only the pointer can close by leaving.
    let own = "  state over = false
  Column(pad: 20px) {
    Box(width: 200px, height: 100px, on hover(inside) => over = inside) {
      Marks(width: .fill, height: .fill)
      if over { Box(background: color.surface) { Text(\"Tuesday: 180\") } }
    }
  }
}
draw Marks {
  func paint(canvas: Canvas, size: Size) { canvas.fill_rect(Rect(0px, 0px, size.width, size.height), color.fill) }";
    let found = findings("1.4.13", own);
    assert!(found[0].contains("isn't closed by Escape"), "{found:?}");
}

/// It goes after its time, wherever the pointer is.
#[test]
fn a_message_that_goes_by_itself_is_not_there_for_the_pointer() {
    let message = |live: &str| {
        let views = format!(
            "  state shown = false
  consume clock
  Column(gap: 8px, pad: 40px, align: .start) {{
    Box(
      on hover(over) {{
        if over {{
          shown = true
          await clock.sleep(2s)
          shown = false
        }}
      }},
    ) {{ Text(\"Pears\") }}
    if shown {{ Layer(anchor: .window_bottom) {{ Box({live}) {{ Text(\"Loaded\") }} }} }}
  }}"
        );
        findings("1.4.13", &views)
    };
    none(&message("live: .polite"));
    none(&message("role: .status"));
    let found = message("");
    assert!(found[0].contains("goes away"), "{found:?}");
}

/// Phones make text larger and stay as narrow as they are. A window of a computer can be wider.
#[test]
fn large_text_in_a_narrow_window() {
    let row = |of: &str, targets: &str| {
        let main = format!(
            "app Tried {{ {targets} window Main {{ Main() }} }}
component Main {{
  {of}(pad: 16px, gap: 4px) {{
    for name in [\"Pears\", \"Apples\", \"Plums\"] {{ Button(name, on click {{}}) }}
  }}
}}
"
        );
        let workspace = open(&main);
        let audit = audit(&workspace, "", false).unwrap();
        (outcome(&audit, "1.4.4"), audit.advice.len())
    };
    assert_eq!(row("Flow", "").1, 0);
    assert_eq!(row("Row", ""), (Outcome::Broken, 0));
    assert_eq!(row("Row", "targets { ios }"), (Outcome::Broken, 0));
    assert_eq!(row("Row", "targets { macos, web }"), (Outcome::Held, 1));
}

/// A text that has no room in a fixed height can still be read, unless it lies on what is below it.
#[test]
fn a_text_that_lies_on_what_is_below_it() {
    let tried = |height: &str, below: &str| {
        let main = format!(
            "app Tried {{ window Main {{ Main() }} }}
component Main {{
  Column(pad: 16px, gap: 4px, align: .start) {{
    Box({height}, width: 200px, align: .top_start) {{ Text(\"Two new letters have come today\") }}
    {below}
  }}
}}
"
        );
        let workspace = open(&main);
        let audit = audit(&workspace, "", false).unwrap();
        assert_eq!(audit.not_tried, Vec::<String>::new());
        let row = audit
            .rows
            .iter()
            .find(|row| row.criterion.number == "1.4.4");
        let of = |all: &[Finding]| -> Vec<(String, String)> {
            let all = all.iter();
            all.map(|one| (one.message.clone(), one.seen[0].clone()))
                .collect()
        };
        (of(&row.unwrap().findings), of(&audit.advice))
    };
    let lies = "and lies on Text \"What is below\".";
    let below = "Text(\"What is below\")";
    // Two lines have room, and the four of a text that is twice as large don't.
    let (broken, advised) = tried("height: 48px", below);
    assert_eq!((broken.len(), advised.len()), (1, 0), "{broken:?}");
    assert!(broken[0].0.contains(lies), "{broken:?}");
    assert_eq!(broken[0].1, "the start, 1280 px wide, text at 200%");
    // Nor do two lines here, which is said once, with the usual size first.
    let (broken, advised) = tried("height: 24px", below);
    assert_eq!((broken.len(), advised.len()), (1, 0), "{advised:?}");
    assert!(broken[0].0.contains(lies), "{broken:?}");
    assert_eq!(broken[0].1, "the start, 1280 px wide");
    let (broken, advised) = tried("min_height: 24px", below);
    assert_eq!((broken.len(), advised.len()), (0, 0));
}

/// In a wide window this has room at twice the size too, and in a narrow one it has two lines.
#[test]
fn what_is_meant_to_lie_on_others() {
    let line = |below: &str| {
        let views = format!(
            "  Column(pad: 16px, gap: 4px) {{
    Box(height: 60px, align: .top_start) {{ Text(\"Two new letters have come today\") }}
    {below}
  }}"
        );
        findings("1.4.4", &views)
    };
    let below = "Text(\"What is below\")";
    let found = line(below);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("Text \"Two new letters have come today\" reaches"));
    assert!(found[0].ends_with(" and lies on Text \"What is below\"."));
    none(&line(""));
    let badge = "Box(background: color.surface, offset_y: -12px) { Text(\"9\") }";
    none(&line(badge));
    let hint =
        "Box { Layer(anchor: .below) { Box(background: color.surface) { Text(\"A hint\") } } }";
    none(&line(hint));
}

/// The test has its own window and usual text until its end, so it passes. What it leaves is looked at with everything around it.
#[test]
fn a_test_runs_as_it_always_does() {
    let main = "app Tried { window Main { Text(\"The start\") } }
component Rows {
  state is_open = false
  Column(pad: 20px, gap: 20px, align: .start) {
    Button(on click => is_open = true) { if font.body.size > 20px { \"More, and larger\" } else { \"More\" } }
    if is_open {
      Row(height: 30px, clip: true) { Text(\"High enough\") }
      Text(\"Faint\", opacity: 40%)
    }
  }
}
test \"opens\" {
  let view = render Rows() at (400px, 300px)
  view.find(.button, \"More\").click()
  expect view.has(.text, \"Faint\")
}
import std.ui.{Button}
";
    let workspace = open(main);
    let audit = audit(&workspace, "", false).unwrap();
    assert_eq!(audit.not_tried, Vec::<String>::new());
    assert_eq!(audit.states, 2);
    let seen = |number: &str| -> Vec<String> {
        let row = audit.rows.iter().find(|row| row.criterion.number == number);
        let found = row.unwrap().findings.iter();
        found.flat_map(|finding| finding.seen.clone()).collect()
    };
    let faint = seen("1.4.3");
    assert!(
        faint.contains(&"the test \"opens\", 1280 px wide".to_owned()),
        "{faint:?}"
    );
    assert!(
        faint.contains(&"the test \"opens\", 1280 px wide, dark".to_owned()),
        "{faint:?}"
    );
    let cut = seen("1.4.4");
    assert_eq!(cut[0], "the test \"opens\", 1280 px wide, text at 200%");
}

/// What `mosaic audit` advises for an app that shows this.
fn advice(views: &str) -> Vec<String> {
    let main =
        format!("app Tried {{ window Main {{ Main() }} }}\ncomponent Main {{\n{views}\n}}\n");
    let workspace = open(&main);
    let audit = audit(&workspace, "", false).unwrap();
    let all = audit.advice.iter().map(|one| one.message.clone()).collect();
    if audit.advice.is_empty() {
        assert!(!audit.page().contains("## Advice"));
    } else {
        // It is said, and breaks nothing.
        assert!(audit.page().contains("\n## Advice\n"));
        assert!(audit.overview(Style::default()).contains("Advice"));
        assert_ne!(audit.exit(), Exit::Problem);
    }
    all
}

#[test]
fn many_presses_of_tab_are_worth_a_word() {
    let page = |first: &str, group: &str, count: usize| {
        advice(&format!(
            "  Column(pad: 16px) {{
    {first}
    Flow({group}, gap: 4px) {{ for i in 0..<{count} {{ Button(\"$i\", on click {{}}) }} }}
    Column(role: .main) {{ Button(\"Go\", on click {{}}) }}
  }}"
        ))
    };
    let toolbar = "role: .toolbar, label: \"Letters\"";
    none(&page("", toolbar, 49));
    none(&page(
        "",
        &format!("{toolbar}, focus_group: .horizontal"),
        60,
    ));
    let found = page("", toolbar, 60);
    assert_eq!(found.len(), 2);
    assert!(found[0].contains("61 presses of Tab to get from the start"));
    assert!(found[1].contains("60 presses of Tab to get through this"));
    // Without a role nobody hears that it is a group, and a link to the main part is a way past it.
    let link = "Text(\"To the main part\", href: \"#main\")";
    none(&page(link, "clip: false", 60));
}

#[test]
fn a_wrong_field_says_why() {
    let field = |field: &str| {
        let views = format!(
            "  state name = \"\"
  Column(pad: 16px, gap: 16px) {{ {field} }}"
        );
        findings("3.3.1", &views)
    };
    let own = |rest: &str| {
        let input =
            "TextInput(focus_ring: .clear, label: \"Town\", value: bind name, height: 24px)";
        field(&format!(
            "Row(use Outline(wrong: true), height: control.height, pad_x: 12px) {{ {input} }} {rest}"
        ))
    };
    none(&field("TextField(label: \"Name\", value: bind name)"));
    let with = |error: &str| {
        field(&format!(
            "TextField(label: \"Name\", value: bind name, error: \"{error}\")"
        ))
    };
    none(&with("Too short"));
    assert_eq!(with(" ").len(), 1);
    assert_eq!(own("").len(), 1);
    none(&own("Text(\"There is no such town\")"));
}

/// Nobody has to be asked about what was seen to be as it should. What no state shows is still a question.
#[test]
fn places_that_were_tried_are_no_question() {
    let left = |number: &str, views: &str| {
        let main = format!("export component Main {{\n{views}\n}}\n");
        let workspace = open(&main);
        let audit = audit(&workspace, "", false).unwrap();
        let mut rows = audit.rows.iter();
        let row = rows.find(|row| row.criterion.number == number).unwrap();
        let places = row.question.as_ref().map_or(0, |asked| asked.places.len());
        (row.outcome, places)
    };
    let hint = "  state more = false
  Column(pad: 40px) {
    Button(on click => more = true) { \"Save\" Tooltip(\"To this device\") }";
    assert_eq!(left("1.4.13", &format!("{hint}\n  }}")), (Outcome::Held, 0));
    let other = "    if more { Button(on click {}) { \"Send\" Tooltip(\"To Ana\") } }";
    let both = format!("{hint}\n{other}\n  }}");
    assert_eq!(left("1.4.13", &both), (Outcome::Open, 1));
    let field = |error: &str| {
        format!("  state name = \"\"\n  TextField(label: \"Name\", value: bind name{error})")
    };
    assert_eq!(
        left("3.3.1", &field(", error: \"Too short\"")),
        (Outcome::Held, 0)
    );
    assert_eq!(left("3.3.1", &field("")), (Outcome::Open, 1));
}

#[test]
fn what_flashes_is_found() {
    let view = |time: &str, side: &str| {
        format!(
            "export component Main {{
  state on = false
  consume clock
  mount {{
    while true {{
      await clock.sleep({time})
      on = !on
    }}
  }}
  Box(size: {side}, background: if on {{ raw #ffffff }} else {{ raw #000000 }})
}}
"
        )
    };
    let found = findings_in(&view("80ms", "400px"), "2.3.1");
    assert_eq!(found, ["this flashes more than three times in a second"]);
    none(&findings_in(&view("200ms", "400px"), "2.3.1"));
    none(&findings_in(&view("80ms", "100px"), "2.3.1"));
    // In a test nothing moves, and here nothing asks for a clock.
    for beside in ["", "Spinner()", "Progress(label: \"All\", value: 40%)"] {
        let drawn = format!(
            "export component Main {{ Column {{ Marks(size: 100px) {beside} }} }}
draw Marks {{
  func paint(canvas: Canvas, size: Size) {{ canvas.fill_rect(Rect(0px, 0px, size.width, size.height), color.fill) }}
}}
test \"shows it\" {{
  let view = render Main()
  expect !view.has(.button, \"Save\")
}}
"
        );
        let workspace = open(&drawn);
        let audit = audit(&workspace, "", false).unwrap();
        assert_eq!(outcome(&audit, "2.3.1"), Outcome::Held, "{beside}");
    }
}

/// Somebody who doesn't see it never hears whether it went well.
#[test]
fn a_message_that_nobody_hears() {
    let after_press = |shown: &str| {
        findings_in(
            &format!(
                "export component Main {{
  state done = false
  Column(gap: 8px, pad: 16px) {{
    Button(\"Save\", on click {{ done = true }})
    Text(\"Nothing is lost\")
    if done {{ {shown} }}
  }}
}}
test \"saves\" {{
  let view = render Main()
  view.find(.button, \"Save\").click()
  expect view.text.contains(\"No room\")
}}
"
            ),
            "4.1.3",
        )
    };
    let text = |more: &str| after_press(&format!("Text(\"No room\", {more})"));
    assert_eq!(text("color: color.text_danger").len(), 1);
    assert_eq!(text("color: color.text_success").len(), 1);
    none(&text("color: color.text_danger, live: .polite"));
    // Nobody knows whether these are messages.
    none(&text("color: color.text_muted"));
    none(&after_press(
        "Text(\"No room\", color: color.text_danger) Button(\"Again\", on click {})",
    ));
    none(&after_press(
        "Row(role: .list_item) { Text(\"No room\", color: color.text_danger) }",
    ));
}

/// What a screen reader or somebody who speaks to the computer goes by.
#[test]
fn roles_get_what_they_promise() {
    let of = |number: &str, views: &str| {
        findings(
            number,
            &format!("  Column(pad: 16px, gap: 16px) {{ {views} }}"),
        )
    };
    let button = "Button(\"Pears\", on click {})";
    let entry = format!("Box(role: .list_item) {{ {button} }}");
    assert_eq!(
        of("1.3.1", &format!("Column(role: .list) {{ {button} }}")).len(),
        1
    );
    none(&of(
        "1.3.1",
        &format!("Column(role: .list) {{ {entry} Box {{ {entry} }} Text(\"Two\") }}"),
    ));
    none(&of(
        "1.3.1",
        &format!("Column(role: .group) {{ {button} }}"),
    ));
    let rows = |head: &str| {
        format!(
            "Column(role: .table) {{ Row({head}) {{ {button} }} Row(role: .table_row) {{ Box(role: .cell) {{ Text(\"1\") }} }} }}"
        )
    };
    assert_eq!(of("1.3.1", &rows("gap: 8px")).len(), 1);
    none(&of("1.3.1", &rows("role: .table_row")));
    let slider = |more: &str| {
        format!(
            "Box(role: .slider, label: \"Width\", size: 40px, focusable: true, on increment {{}}, on decrement {{}}{more})"
        )
    };
    assert_eq!(of("4.1.2", &slider("")).len(), 1);
    none(&of("4.1.2", &slider(", value_now: 0.0, value_max: 9.0")));
    none(&of("4.1.2", &slider(", value_text: \"narrow\"")));
    // The checker doesn't know what is written there.
    let called = |label: &str, written: &str| {
        format!(
            "for n in [1] {{ Box(role: .button, label: \"{label} $n\", size: 40px, on click {{}}) {{ Text(\"{written}\") }} }}"
        )
    };
    assert_eq!(of("2.5.3", &called("Channel", "CH $n")).len(), 1);
    none(&of("2.5.3", &called("Channel", "Channel $n")));
    none(&of("2.5.3", &called("Channel", "$n")));
    none(&of("2.5.3", &called("CH", "Ctrl+C: CH $n")));
    none(&of(
        "2.5.3",
        "DateField(label: \"Due\", value: none, on change(day) {})",
    ));
    // It works as long as somebody holds it, and hears of no click.
    let held = |size: u32| {
        format!(
            "Box(role: .button, label: \"Up\", size: {size}px, on pointer_down {{}}) {{ Icon(.chevron_up, size: 8px) }}"
        )
    };
    assert_eq!(of("2.5.8", &held(16)).len(), 1);
    none(&of("2.5.8", &held(24)));
}

/// Pages have a stop for Tab there, which a screen reader reads out.
#[test]
fn what_scrolls_sideways_has_a_name() {
    let of = |views: &str| findings("4.1.2", &format!("  Column(width: .fill) {{ {views} }}"));
    let wide = "Text(\"a\", width: 2000px)";
    let found = of(&format!("Scroll(axis: .horizontal) {{ {wide} }}"));
    assert_eq!(
        found,
        ["Tab goes to this to scroll it sideways, and it has no name"]
    );
    for views in [
        &*format!("Scroll(axis: .horizontal, label: \"Plan\") {{ {wide} }}"),
        // The name of the only thing in it.
        &format!("Scroll(axis: .horizontal) {{ Box(role: .group, label: \"Plan\") {{ {wide} }} }}"),
        "Table(label: \"Prices\", rows: [1], key: n => \"$n\", columns: [TableColumn(\"Price\", text: n => \"$n\")], least_width: 2000px)",
        "Table(label: \"Prices\", rows: (0..<300).map(n => n), key: n => \"$n\", columns: [TableColumn(\"Price\", text: n => \"$n\")], least_width: 2000px)",
        // It says that it is no stop.
        &format!("Scroll(axis: .horizontal, focusable: false) {{ {wide} }}"),
        // Tab goes to what is in it.
        &format!("Scroll(axis: .horizontal) {{ {wide}\n Button(\"Go\", on click {{}}) }}"),
        // Its strip has the name that it was given.
        "Carousel(\"Rooms\", item_width: 340px) { for i in 0..<6 { Card { Text(\"$i\") } } }",
        // Nothing to scroll.
        "Scroll(axis: .horizontal) { Text(\"a\") }",
    ] {
        none(&of(views));
    }
    // A component without a program, as in a library, can be for pages too.
    let alone = format!(
        "export component Plan {{ Column(width: .fill) {{ Scroll(axis: .horizontal) {{ {wide} }} }} }}\n"
    );
    assert_eq!(findings_in(&alone, "4.1.2").len(), 1);
}

/// The numbers come first, then level A, then the rest. What one change solves is said once, however often it was seen.
#[test]
fn the_summary_is_short() {
    let texts: String = (0..8)
        .map(|i| format!("    Text(\"Line {i}\", opacity: 40%)\n"))
        .collect();
    let main = format!(
        "app Tried {{ window Main {{ Main() }} }}
component Main {{
  state name = \"\"
  Column(pad: 16px) {{
    TextField(label: \"Name\", value: bind name, error: \" \")
    Box(height: 100px)
{texts}  }}
}}
"
    );
    let workspace = open(&main);
    let audit = audit(&workspace, "", false).unwrap();
    let text = audit.text(Style::default());
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("WCAG 2.2 AA for shop: 2 criteria failed")
    );
    assert!(lines.next().unwrap().starts_with("55 criteria: 2 failed, "));
    let at = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}:\n{text}"));
    assert!(at("\n3.3.1 Error Identification, level A, 1 place\n") < at("\n1.4.3 "));
    assert!(at("\n1.4.3 Contrast (Minimum), level AA, 8 places\n") < at("change: #"));
    assert!(text.contains("main.mos:12:5 and 2 more"), "{text}");
    assert!(text.contains("the start, 1280 px wide, and "), "{text}");
    assert!(
        text.contains("\nFor a person to look at: 1.3.1, "),
        "{text}"
    );
    assert!(text.contains("are in audit.md\n") && audit.is_cut());
    assert!(text.lines().count() < 25, "{text}");
    // Programs get the same, with all places.
    let json = audit.json();
    let findings = json.at("findings").and_then(Json::as_arr).unwrap();
    assert_eq!(findings.len(), 2);
    let word = |key: &str| findings[1].at(key).and_then(Json::as_str);
    assert_eq!(word("criterion"), Some("1.4.3"));
    assert_eq!((word("level"), word("wanted")), (Some("AA"), Some("4.5:1")));
    assert_eq!(word("measured"), Some("2.51:1"));
    assert!(word("change").unwrap().ends_with(" would be enough."));
    let also = findings[1].at("also_at").and_then(Json::as_arr).unwrap();
    assert_eq!(also.len(), 7);
    let summary = json.at("summary").unwrap();
    assert_eq!(summary.at("failed").and_then(Json::as_i64), Some(2));
}

#[test]
fn errors_come_first() {
    let workspace = open("export component App { Text(1 + \"a\") }\n");
    assert!(matches!(
        audit(&workspace, "", false),
        Err(Refusal::Errors(_))
    ));
}

/// What stands around it is looked at, and the rest is said.
#[test]
fn a_picture_that_takes_long_is_not_looked_at() {
    let main = "app Tried { window Main { Main() } }
draw Hills {
  func pixel(at: Point, size: Size) -> Color {
    var high = 0
    for i in 0..<50 { high += i }
    return if high > 0 { #ffffff } else { #000000 }
  }
}
component Main {
  Column(pad: 20px, gap: 20px) {
    Box {
      Hills(width: 200px, height: 100px)
      Text(\"On the hills\", color: #eeeeee)
    }
    Text(\"Faint\", opacity: 40%)
  }
}
import std.drawing.{Point, Size}
";
    let workspace = open(main);
    let audit = audit(&workspace, "", false).unwrap();
    let [why] = &audit.not_tried[..] else {
        panic!("{:?}", audit.not_tried);
    };
    assert!(why.starts_with("what `main.mos:"), "{why}");
    let row = audit
        .rows
        .iter()
        .find(|row| row.criterion.number == "1.4.3");
    let found = &row.unwrap().findings;
    assert!(
        found.iter().all(|one| one.message.contains("Faint")),
        "{found:?}"
    );
    assert_eq!(outcome(&audit, "1.4.3"), Outcome::Broken);
}

/// It has an end for a program that has none.
#[test]
fn a_program_that_computes_in_every_frame() {
    let main = "app Tried { window Main { Main() } }
component Main {
  consume clock
  state sum = 0
  mount {
    while true {
      await clock.frame()
      for i in 0..<20_000 { if i % 7 == 3 { sum = i } }
    }
  }
  Column(pad: 20px, gap: 20px, align: .start) {
    for name in [\"Pears\", \"Apples\", \"Plums\"] key name {
      Button(on click => sum = 0) {
        name
        Tooltip(\"Buy some\")
      }
    }
    Text(\"Faint\", opacity: 40%)
  }
}
import std.ui.{Button, Tooltip}
";
    let workspace = open(main);
    let audit = audit(&workspace, "", false).unwrap();
    assert_eq!(outcome(&audit, "1.4.3"), Outcome::Broken);
    let cut = |why: &String| why.contains("only a part of the way with Tab");
    assert!(audit.not_tried.iter().all(cut), "{:?}", audit.not_tried);
    assert_ne!(audit.not_tried, Vec::<String>::new());
}

/// Each state is made once for all that can be around it. If one of these changes the program, the next one begins anew, unless that takes long.
#[test]
fn a_state_is_the_same_with_everything_around_it() {
    let seen = |rounds: &str| {
        let main = format!(
            "app Tried {{ window Main {{ Text(\"The start\") }} }}
component Page {{
  state was_large = false
  Column(pad: 20px, gap: 20px, align: .start, on resize {{ if font.body.size > 20px {{ was_large = true }} }}) {{
    Text(\"Many words\")
    if was_large {{ Text(\"Faint\", opacity: 40%) }}
  }}
}}
test \"shows words\" {{
  var last = 0
  for i in 0..<{rounds} {{ if i % 7 == 3 {{ last = i }} }}
  let page = render Page()
  expect page.has(.text, \"Many words\") && last > 0
}}
"
        );
        let workspace = open(&main);
        let audit = audit(&workspace, "", false).unwrap();
        assert_eq!(audit.not_tried, Vec::<String>::new());
        let row = audit
            .rows
            .iter()
            .find(|row| row.criterion.number == "1.4.3");
        let found = row.unwrap().findings.iter();
        let seen = found.flat_map(|finding| finding.seen.clone());
        seen.collect::<Vec<String>>()
    };
    let large = "the test \"shows words\", 1280 px wide, text at 200%";
    assert_eq!(seen("10"), [large]);
    let seen = seen("1_000_000");
    assert!(seen.len() > 1 && seen[0] == large, "{seen:?}");
}

/// Whoever makes text larger does it in a window that is there already. This one only measures itself when it gets another width.
#[test]
fn text_gets_larger_in_a_window_that_is_there() {
    let main = "app Tried { window Main { Text(\"The start\") } }
component Page {
  state width = 0px
  state high = 0px
  Column(width: .fill, pad: 20px, align: .start, on resize(size) {
    if size.width != width {
      width = size.width
      high = font.body.line
    }
  }) {
    Box(width: 200px, height: high, clip: true) { Text(\"Many words\") }
  }
}
test \"shows words\" {
  let page = render Page() at (500px, 400px)
  expect page.has(.text, \"Many words\")
}
";
    let workspace = open(main);
    let audit = audit(&workspace, "", false).unwrap();
    assert_eq!(audit.not_tried, Vec::<String>::new());
    let row = audit
        .rows
        .iter()
        .find(|row| row.criterion.number == "1.4.4");
    let found = row.unwrap().findings.iter();
    let seen: Vec<String> = found.flat_map(|finding| finding.seen.clone()).collect();
    assert_eq!(
        seen,
        ["the test \"shows words\", 320 px wide, text at 200%"]
    );
}

/// The row has another color under the pointer, and the edge of the box is gone then. In the row that is chosen it is gone without it.
#[test]
fn controls_can_be_seen_under_the_pointer() {
    let row = |under: &str, chosen: &str| {
        let views = format!(
            "  state on = false
  Row(pad: 20px, role: .option, selected: {chosen}, background: #ffffff, when hovered {{ set background = {under} }}) {{
    Box(role: .checkbox, checked: on, label: \"Paid\", width: 24px, height: 24px, border: Border(color: #767676, width: 2px), on click => on = !on)
  }}"
        );
        findings("1.4.11", &views)
    };
    none(&row("#ffffff", "false"));
    let found = row("#8a8a8a", "false");
    let [only] = &found[..] else {
        panic!("{found:?}");
    };
    assert!(
        only.starts_with("Under the pointer: The outline of "),
        "{only}"
    );
    // Without the pointer it says so by itself, and only once.
    let faint = "  Box(role: .checkbox, checked: false, label: \"Paid\", width: 24px, height: 24px, border: Border(color: #dddddd, width: 2px), on click {})";
    let found = findings("1.4.11", faint);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("The outline of "), "{found:?}");
    none(&findings("1.4.3", faint));
}
