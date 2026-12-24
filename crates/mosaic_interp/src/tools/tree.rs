//! Trees as text, and what is different between two of them.

use mosaic_abi::Tristate;

use crate::testing::Item;

/// A line of a tree that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// The same in both.
    Same(String),
    /// Only in the one before.
    Gone(String),
    /// Only in the one after.
    New(String),
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Same(line) => write!(f, "  {line}"),
            Self::Gone(line) => write!(f, "- {line}"),
            Self::New(line) => write!(f, "+ {line}"),
        }
    }
}

/// Lines in the middle that are compared one with each other, at most. More count as changed altogether.
const MOST: usize = 2000;

/// The lines that are different in two trees, with the lines around them that say where they are: those with less indentation above. Empty
/// if nothing changed.
pub fn difference(before: &str, after: &str) -> Vec<Line> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let start = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let same_at_end = a[start..].iter().rev().zip(b[start..].iter().rev());
    let end = same_at_end.take_while(|(a, b)| a == b).count();
    let (from, to) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    if from.is_empty() && to.is_empty() {
        return Vec::new();
    }
    let owned = |line: &&str| (*line).to_owned();
    let mut lines: Vec<Line> = a[..start].iter().map(owned).map(Line::Same).collect();
    if from.len() > MOST || to.len() > MOST {
        lines.extend(from.iter().map(owned).map(Line::Gone));
        lines.extend(to.iter().map(owned).map(Line::New));
    } else {
        compare(from, to, &mut lines);
    }
    without_most_of_the_same(lines)
}

/// The longest common part of two lists of lines, by the usual table.
fn compare(from: &[&str], to: &[&str], lines: &mut Vec<Line>) {
    let width = to.len() + 1;
    let mut longest = vec![0u16; (from.len() + 1) * width];
    for i in (0..from.len()).rev() {
        for j in (0..to.len()).rev() {
            longest[i * width + j] = if from[i] == to[j] {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < from.len() || j < to.len() {
        if i < from.len() && j < to.len() && from[i] == to[j] {
            lines.push(Line::Same(from[i].to_owned()));
            (i, j) = (i + 1, j + 1);
        } else if j == to.len()
            || i < from.len() && longest[(i + 1) * width + j] >= longest[i * width + j + 1]
        {
            lines.push(Line::Gone(from[i].to_owned()));
            i += 1;
        } else {
            lines.push(Line::New(to[j].to_owned()));
            j += 1;
        }
    }
}

fn without_most_of_the_same(lines: Vec<Line>) -> Vec<Line> {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut keep = vec![false; lines.len()];
    let mut below = 0;
    for (at, line) in lines.iter().enumerate().rev() {
        match line {
            Line::Same(text) => {
                if indent(text) < below {
                    keep[at] = true;
                    below = indent(text);
                }
            }
            Line::Gone(text) | Line::New(text) => {
                keep[at] = true;
                below = indent(text);
            }
        }
    }
    let kept = lines.into_iter().zip(keep);
    kept.filter_map(|(line, keep)| keep.then_some(line))
        .collect()
}

/// The accessibility tree as text: one line for each item, indented.
pub fn show_items(items: &[Item]) -> String {
    let mut out = String::new();
    for item in items {
        let mut line = format!("{:1$}{2}", "", item.depth as usize * 2, item.role.name());
        let quoted = |text: &str| mosaic_base::json::Json::from(text).to_string();
        if !item.label.is_empty() {
            line += &format!(" {}", quoted(&item.label));
        }
        if !item.value.is_empty() {
            line += &format!(" = {}", quoted(&item.value));
        }
        if item.level != 0 {
            line += &format!(" level {}", item.level);
        }
        line += match item.checked {
            Tristate::On => " checked",
            Tristate::Off => " unchecked",
            Tristate::Mixed => " partly checked",
            Tristate::Unset => "",
        };
        line += match item.expanded {
            Tristate::On => " open",
            Tristate::Off => " closed",
            _ => "",
        };
        line += if item.selected { " selected" } else { "" };
        line += if item.disabled { " disabled" } else { "" };
        if !item.hint.is_empty() {
            line += &format!(" ({})", item.hint);
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::difference;

    fn show(before: &str, after: &str) -> String {
        let lines = difference(before, after);
        lines.iter().map(|line| format!("{line}\n")).collect()
    }

    #[test]
    fn shows_only_what_changed_and_where() {
        let before = "App\n  Row\n    Text \"0\"\n    Button\n  Row\n    Text \"x\"\n";
        let after =
            "App\n  Row\n    Text \"1\"\n    Button\n  Row\n    Text \"x\"\n    Text \"y\"\n";
        assert_eq!(
            show(before, after),
            "  App\n    Row\n-     Text \"0\"\n+     Text \"1\"\n    Row\n+     Text \"y\"\n"
        );
        assert_eq!(show(before, before), "");
        assert_eq!(show("", "A\n"), "+ A\n");
    }

    #[test]
    fn follows_lines_that_move() {
        assert_eq!(show("a\nb\nc\nd\n", "a\nc\nd\nb\n"), "- b\n+ b\n");
    }
}
