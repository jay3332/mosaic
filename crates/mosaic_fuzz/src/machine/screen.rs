//! What a test sees and does.

use super::*;
use crate::eval::stop;

/// Something on the screen with a role.
#[derive(Clone, Debug)]
pub struct Item {
    /// Its role.
    pub role: &'static str,
    /// Its label.
    pub label: String,
    /// The value of a text field.
    pub value: String,
    /// Whether a checkbox is checked.
    pub checked: Option<bool>,
    /// The level of a heading.
    pub level: i128,
    /// Whether it does nothing when it is clicked.
    pub is_disabled: bool,
    node: usize,
}

impl Eval<'_> {
    fn value_of(&self, node: usize, name: &str) -> Option<&Value> {
        let Shown::Node(decl) = self.screen.nodes[node].decl else {
            return self.screen.nodes[node].values.first();
        };
        let at = decl.args.iter().position(|(label, arg)| {
            !matches!(arg, NodeArg::Raw(_)) && label.map_or(name == "text", |label| label == name)
        })?;
        Some(&self.screen.nodes[node].values[at])
    }

    fn text_of(&self, node: usize, name: &str) -> String {
        self.value_of(node, name)
            .map_or(String::new(), |v| v.as_str().to_string())
    }

    fn kind_of(&self, node: usize) -> &'static str {
        match self.screen.nodes[node].decl {
            Shown::Text => "Text",
            Shown::Node(decl) => decl.name,
        }
    }

    /// The texts in something, in tree order.
    fn texts(&self, x: Content, all: &mut Vec<String>) {
        if let Content::Node(node) = x {
            match self.kind_of(node) {
                "Text" | "Heading" => all.push(self.text_of(node, "text")),
                "Checkbox" | "Switch" => all.push(self.text_of(node, "label")),
                "TextField" => {
                    let value = self.text_of(node, "value");
                    all.push(if value.is_empty() {
                        self.text_of(node, "placeholder")
                    } else {
                        value
                    });
                }
                _ => {}
            }
        }
        for inner in self.contents(x) {
            self.texts(inner, all);
        }
    }

    fn items_in(&self, x: Content, all: &mut Vec<Item>) {
        if let Content::Node(node) = x {
            let is_disabled = matches!(self.value_of(node, "disabled"), Some(Value::Bool(true)));
            let item = |role, label| Item {
                role,
                label,
                value: String::new(),
                checked: None,
                level: 0,
                is_disabled,
                node,
            };
            let checked = || {
                Some(matches!(
                    self.value_of(node, "value"),
                    Some(Value::Bool(true))
                ))
            };
            let found = match self.kind_of(node) {
                "Button" => {
                    let mut texts = Vec::new();
                    self.texts(x, &mut texts);
                    Some(item("button", texts.join(" ")))
                }
                "Checkbox" => Some(Item {
                    checked: checked(),
                    ..item("checkbox", self.text_of(node, "label"))
                }),
                "Switch" => Some(Item {
                    checked: checked(),
                    ..item("switch", self.text_of(node, "label"))
                }),
                "TextField" => {
                    let value = self.text_of(node, "value");
                    Some(Item {
                        value,
                        ..item("text_field", self.text_of(node, "label"))
                    })
                }
                "Text" => {
                    Some(item("text", self.text_of(node, "text"))).filter(|i| !i.label.is_empty())
                }
                "Heading" => Some(Item {
                    level: self.value_of(node, "level").map_or(2, Value::as_int),
                    ..item("heading", self.text_of(node, "text"))
                }),
                _ => None,
            };
            if let Some(found) = found {
                // These give their label as a property, and have a text with it too.
                let text = (found.checked.is_some() && !found.label.is_empty())
                    .then(|| item("text", found.label.clone()));
                all.push(found);
                all.extend(text);
                return;
            }
        }
        for inner in self.contents(x) {
            self.items_in(inner, all);
        }
    }

    /// Everything on the screen that has a role.
    pub fn items_shown(&self) -> Vec<Item> {
        let mut all = Vec::new();
        if let Some(window) = self.screen.window {
            self.items_in(Content::Place(window), &mut all);
        }
        all
    }

    fn find(&self, role: &str, label: &str) -> Result<Item, Exit> {
        let mut found: Vec<Item> = self.items_shown();
        found.retain(|i| i.role == role && i.label == label);
        if found.len() == 1 {
            Ok(found.remove(0))
        } else {
            stop("test.not_found")
        }
    }

    fn click(&mut self, item: &Item) -> Result<(), Exit> {
        if !item.is_disabled {
            let (event, args) = match item.checked {
                Some(checked) => ("change", vec![Value::Bool(!checked)]),
                None => ("click", Vec::new()),
            };
            self.turn(|this| this.node_event(item.node, event, args))?;
        }
        self.idle()
    }

    /// Presses a key that no control uses, and says whether a handler does. Only the outermost view has some.
    fn press(&mut self, key: &str) -> Result<bool, Exit> {
        let mut nodes = self.screen.nodes.iter().filter(|n| !n.is_gone);
        let found = nodes.find_map(|n| match n.decl {
            Shown::Node(decl) if decl.handlers.iter().any(|h| h.key.is_some()) => {
                Some((&decl.handlers[..], n.at))
            }
            _ => None,
        });
        let Some((handlers, at)) = found else {
            return Ok(false);
        };
        let mut is_used = false;
        self.turn(|this| {
            is_used = this.offer_key(handlers, at, key)?;
            Ok(())
        })?;
        Ok(is_used)
    }

    /// Does one step of a test.
    pub fn act(&mut self, action: &Action) -> Result<(), Exit> {
        match action {
            Action::Click(role, label) => {
                let item = self.find(role, label)?;
                self.click(&item)
            }
            Action::ClickAt(role, at) => {
                let mut items = self.items_shown();
                items.retain(|i| i.role == *role);
                match items.get(*at) {
                    Some(item) => self.click(&item.clone()),
                    None => stop("list.index"),
                }
            }
            Action::Type(label, text) => {
                let item = self.find("text_field", label)?;
                let mut typed = String::new();
                // First, everything in it is selected. Without that, the place of the caret counts.
                if self.press("a")? {
                    return Err(Exit::Fuel);
                }
                self.idle()?;
                if text.is_empty() && !self.press("backspace")? && !item.value.is_empty() {
                    self.turn(|this| this.node_event(item.node, "change", vec![Value::text("")]))?;
                }
                for c in text.chars() {
                    let before = self.text_of(item.node, "value");
                    if self.press(c.encode_utf8(&mut [0; 4]))? {
                        self.idle()?;
                        // A text that the program has changed may not be selected any more.
                        if !self.screen.nodes[item.node].is_gone
                            && self.text_of(item.node, "value") != before
                        {
                            return Err(Exit::Fuel);
                        }
                        continue;
                    }
                    if self.screen.nodes[item.node].is_gone {
                        continue;
                    }
                    typed.push(c);
                    if typed == before {
                        continue;
                    }
                    let value = Value::text(&typed);
                    self.turn(|this| this.node_event(item.node, "change", vec![value]))?;
                    // Each key is an action of its own, so works in the background arrive before the next.
                    self.idle()?;
                    typed = self.text_of(item.node, "value");
                }
                self.idle()
            }
            Action::Advance(time) => self.advance(*time),
            Action::Resize(..) => Ok(()),
            Action::Press(key) => {
                self.press(key)?;
                self.idle()
            }
            Action::Raw(_) | Action::Given(..) => Err(Exit::Fuel),
            Action::Text => {
                let mut texts = Vec::new();
                if let Some(window) = self.screen.window {
                    self.texts(Content::Place(window), &mut texts);
                }
                let all = texts.join(" ");
                let words: Vec<&str> = all
                    .split([' ', '\n', '\t'])
                    .filter(|w| !w.is_empty())
                    .collect();
                self.output.push(format!("text: {}", words.join(" ")));
                Ok(())
            }
            Action::Spoken => {
                let spoken: Vec<String> = self.items_shown().iter().map(spoken).collect();
                self.output.push(format!("spoken: {}", spoken.join(" | ")));
                Ok(())
            }
            Action::Value(label) => {
                let item = self.find("text_field", label)?;
                self.output.push(format!("value: {}", item.value));
                Ok(())
            }
        }
    }
}

/// What a screen reader says.
fn spoken(item: &Item) -> String {
    let role = if item.role == "text" {
        String::new()
    } else {
        item.role.replace('_', " ")
    };
    let role = if item.role == "heading" {
        format!("heading level {}", item.level)
    } else {
        role
    };
    let checked = item
        .checked
        .map_or("", |c| if c { "checked" } else { "not checked" });
    let disabled = if item.is_disabled { "disabled" } else { "" };
    let parts = [&item.label, &role, &item.value, checked, disabled];
    parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
