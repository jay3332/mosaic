use super::*;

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
";

fn open(main: &str) -> Workspace {
    let mut workspace = Workspace::in_memory("shop");
    workspace.set_modules(&[("main.mos", main)]);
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
    let changed = audit(&changed, &again, false).unwrap();
    assert_eq!(outcome(&changed, "1.1.1"), Outcome::Open);
    assert!(
        changed
            .page()
            .contains("> Before the last change: yes, Ada Lovelace")
    );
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
        text.contains("1.4.3 Contrast (Minimum)\n  main.mos:3:"),
        "{text}"
    );
    assert!(audit.page().contains("`access.contrast`, The logo\n"));
    assert_eq!(audit.exit(), Exit::Problem);
}

#[test]
fn errors_come_first() {
    let workspace = open("export component App { Text(1 + \"a\") }\n");
    assert!(matches!(
        audit(&workspace, "", false),
        Err(Refusal::Errors(_))
    ));
}
