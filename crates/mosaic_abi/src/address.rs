//! Where links lead. Programs show addresses that strangers have written, so there is one rule for all targets, and
//! `addresses.txt` has the cases that every implementation of it is tested with.

/// What begins an address outside of the program. Nothing else is ever opened: `javascript:` runs in the page, `file:`
/// starts programs on some systems, and what others do is decided by whoever has registered them.
const SCHEMES: [&str; 5] = ["http", "https", "mailto", "tel", "sms"];

/// Where an address leads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Address<'a> {
    /// To a place in the program, such as `/notes/7`, or to a part of the page that is shown, such as `#prices`. The router shows it.
    Inside(&'a str),
    /// To something that the system opens: a page, or a new mail, call or message.
    Outside(&'a str),
}

impl<'a> Address<'a> {
    /// Reads the address of a link, without the spaces around it. `None` if it leads nowhere: then no target follows it.
    pub fn read(text: &'a str) -> Option<Self> {
        let text = text.trim_matches(' ');
        // Browsers leave some of these out, so that `java\tscript:` would be something else than it seems to be.
        if text.contains(char::is_control) {
            return None;
        }
        if let Some(rest) = text.strip_prefix('/') {
            // `//a.b` and `/\a.b` are other sites to a browser.
            return (!rest.starts_with(['/', '\\'])).then_some(Self::Inside(text));
        }
        if let Some(part) = text.strip_prefix('#') {
            // In the page that is shown.
            return (!part.is_empty()).then_some(Self::Inside(text));
        }
        let (scheme, rest) = text.split_once(':')?;
        let is_known = SCHEMES.iter().any(|s| scheme.eq_ignore_ascii_case(s));
        let is_whole = !rest.is_empty() && !rest.starts_with(' ');
        (is_known && is_whole).then_some(Self::Outside(text))
    }

    /// Whether the system may open this address.
    pub fn is_outside(text: &'a str) -> bool {
        matches!(Self::read(text), Some(Self::Outside(_)))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::Address;
    use std::string::String;

    #[test]
    fn addresses_of_the_table() {
        let mut count = 0;
        for line in include_str!("../addresses.txt").lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (wanted, address) = line.split_once(' ').expect("a word and an address");
            let mut text = String::from(address.trim_matches('"'));
            for (code, is) in [
                ("\\t", "\t"),
                ("\\n", "\n"),
                ("\\r", "\r"),
                ("\\u0001", "\u{1}"),
                ("\\u0085", "\u{85}"),
                ("\\\\", "\\"),
            ] {
                text = text.replace(code, is);
            }
            let found = match Address::read(&text) {
                Some(Address::Inside(to)) if to == text.trim() => "inside",
                Some(Address::Outside(to)) if to == text.trim() => "outside",
                Some(_) => "another address",
                None => "nowhere",
            };
            assert_eq!(found, wanted, "{address}");
            count += 1;
        }
        assert!(count > 40);
    }
}
