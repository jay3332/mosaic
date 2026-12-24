//! The productions of the specification, read from the text of its chapters.

/// What a production is made of, as "Reading the productions" in chapter 3 explains it.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A token or another production.
    Name(String),
    /// A word or sign in quotes.
    Quoted(String),
    /// `<mark>`
    Mark(String),
    /// `A | B`: the first that matches.
    Choice(Vec<Node>),
    /// `A B`
    Sequence(Vec<Node>),
    /// `A?`
    Optional(Box<Node>),
    /// `A*`, or `A+` if it is needed at least once.
    Repeated(Box<Node>, bool),
    /// `&A`
    Ahead(Box<Node>),
    /// `!A`
    Not(Box<Node>),
}

/// The productions in the code blocks of a chapter that are marked `grammar`, in order.
pub fn productions(chapter: &str) -> Vec<(String, Node)> {
    let mut all = Vec::new();
    let mut block: Option<String> = None;
    for line in chapter.lines() {
        match &mut block {
            None if line.trim_start().starts_with("```grammar") => block = Some(String::new()),
            None => {}
            Some(_) if line.trim_start().starts_with("```") => all.extend(
                block
                    .take()
                    .map(|text| in_block(&text))
                    .into_iter()
                    .flatten(),
            ),
            Some(text) => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    all
}

/// Each production starts at the beginning of a line; the lines after it that belong to it are
/// indented.
fn in_block(text: &str) -> Vec<(String, Node)> {
    let mut parts: Vec<String> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        if line.starts_with(char::is_whitespace) {
            let last = parts.last_mut().expect("the first line isn't indented");
            last.push(' ');
            last.push_str(line);
        } else {
            parts.push(line.to_string());
        }
    }
    parts.iter().map(|part| production(part)).collect()
}

/// Reads `Name = …`.
pub fn production(text: &str) -> (String, Node) {
    let (name, body) = text.split_once('=').expect("a production has a `=`");
    let mut reader = Reader { rest: body };
    let node = reader.choice();
    assert!(
        reader.peek().is_none(),
        "`{}` is out of place in `{name}`",
        reader.rest
    );
    (name.trim().to_string(), node)
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    fn takes(&mut self, sign: char) -> bool {
        let is = self.peek() == Some(sign);
        if is {
            self.rest = &self.rest[sign.len_utf8()..];
        }
        is
    }

    /// Takes the text up to and with this sign, and gives what is before it.
    fn until(&mut self, sign: char) -> String {
        let (text, rest) = self.rest.split_once(sign).expect("it is closed");
        self.rest = rest;
        text.to_string()
    }

    fn choice(&mut self) -> Node {
        let mut options = vec![self.sequence()];
        while self.takes('|') {
            options.push(self.sequence());
        }
        if options.len() == 1 {
            options.remove(0)
        } else {
            Node::Choice(options)
        }
    }

    fn sequence(&mut self) -> Node {
        let mut parts = Vec::new();
        while self.peek().is_some_and(|c| !matches!(c, '|' | ')')) {
            parts.push(self.repeated());
        }
        assert!(
            !parts.is_empty(),
            "an alternative is empty at `{}`",
            self.rest
        );
        if parts.len() == 1 {
            parts.remove(0)
        } else {
            Node::Sequence(parts)
        }
    }

    fn repeated(&mut self) -> Node {
        if self.takes('&') {
            return Node::Ahead(Box::new(self.repeated()));
        }
        if self.takes('!') {
            return Node::Not(Box::new(self.repeated()));
        }
        let mut node = if self.takes('(') {
            let node = self.choice();
            assert!(self.takes(')'), "`)` is missing at `{}`", self.rest);
            node
        } else if self.takes('"') {
            Node::Quoted(self.until('"'))
        } else if self.takes('<') {
            Node::Mark(self.until('>'))
        } else {
            let end = self
                .rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .unwrap_or(self.rest.len());
            assert!(end > 0, "can't read `{}`", self.rest);
            let name = self.rest[..end].to_string();
            self.rest = &self.rest[end..];
            Node::Name(name)
        };
        // A suffix touches what it belongs to.
        while let Some(sign) = self
            .rest
            .chars()
            .next()
            .filter(|c| matches!(c, '?' | '*' | '+'))
        {
            self.rest = &self.rest[1..];
            node = match sign {
                '?' => Node::Optional(Box::new(node)),
                _ => Node::Repeated(Box::new(node), sign == '+'),
            };
        }
        node
    }
}
