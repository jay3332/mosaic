//! What JavaScript has for texts and numbers.

use mosaic_base::Symbol;

use super::library::place;
use super::regex::{Found, Regex};
use super::run::{Browser, Result, asks, type_error};
use super::value::{Kind, V, fixed, number_text};

fn regex<'a>(text: Symbol) -> Result<'a, Regex> {
    Regex::new(text.as_str()).map_or_else(|| asks(format!("the regular expression `{text}`")), Ok)
}

impl<'a> Browser<'a> {
    /// What the runtime asks an object for that takes texts apart: `new TextEncoder().encode(text)` and so on.
    pub fn tool_of_text(&self, tool: &str, given: &V<'a>) -> Result<'a> {
        if tool == "TextDecoder" {
            let numbers = self.items(given)?;
            let bytes = numbers
                .iter()
                .map(|byte| Ok(self.number(byte)? as i64 as u8))
                .collect::<Result<'a, Vec<u8>>>()?;
            return match String::from_utf8(bytes) {
                Ok(text) => Ok(V::str(text)),
                Err(_) => type_error("this isn't UTF-8"),
            };
        }
        let text = self.text(given)?;
        if tool == "TextEncoder" {
            let bytes = text.bytes().map(|byte| V::Num(f64::from(byte)));
            return Ok(V::list(bytes.collect()));
        }
        // Below the first mark that joins the character before it, only one pair belongs together.
        if text.contains("\r\n") || text.chars().any(|c| c >= '\u{300}') {
            return asks("where characters of this text end");
        }
        let parts = text.chars().map(|c| {
            let part = V::object(Kind::Plain);
            let c = V::str(c.encode_utf8(&mut [0; 4]));
            self.set_at(&part, &V::str("segment"), c)?;
            Ok(part)
        });
        Ok(V::list(parts.collect::<Result<'a, _>>()?))
    }

    pub fn text_method(&self, own: &str, name: &str, args: &[V<'a>]) -> Result<'a> {
        self.go_through(own.len())?;
        let text = |i: usize| match args.get(i) {
            Some(v) => self.text(v),
            None => Ok("undefined".into()),
        };
        let number = |i: usize, or: f64| match args.get(i) {
            None | Some(V::Undefined) => Ok(or),
            Some(v) => self
                .number(v)
                .map(|x| if x.is_nan() { 0.0 } else { x.trunc() }),
        };
        let units = || own.encode_utf16().collect::<Vec<u16>>();
        if let Some(Kind::Regex(regex)) = args.first().and_then(V::kind) {
            return self.with_regex(own, name, *regex, &args[1..]);
        }
        let place_of = |at: Option<usize>| {
            at.map_or(V::Num(-1.0), |at| V::int(own[..at].encode_utf16().count()))
        };
        Ok(match name {
            "toString" => V::str(own),
            "trim" => V::str(own.trim()),
            "trimStart" => V::str(own.trim_start()),
            "trimEnd" => V::str(own.trim_end()),
            "toUpperCase" => V::str(own.to_uppercase()),
            "toLowerCase" => V::str(own.to_lowercase()),
            "startsWith" if args.len() < 2 => V::Bool(own.starts_with(&*text(0)?)),
            "endsWith" if args.len() < 2 => V::Bool(own.ends_with(&*text(0)?)),
            "includes" if args.len() < 2 => V::Bool(own.contains(&*text(0)?)),
            "indexOf" if args.len() < 2 => place_of(own.find(&*text(0)?)),
            "indexOf" => {
                let from = number(1, 0.0)?.clamp(0.0, units().len() as f64) as usize;
                let (units, part) = (units(), text(0)?.encode_utf16().collect::<Vec<u16>>());
                let mut places = from..=units.len().saturating_sub(part.len());
                places
                    .find(|i| units[*i..].starts_with(&part))
                    .map_or(V::Num(-1.0), V::int)
            }
            "lastIndexOf" if args.len() < 2 => place_of(own.rfind(&*text(0)?)),
            "slice" | "substring" => {
                let units = units();
                let limit = |x: f64| match name {
                    "slice" => place(x, units.len()),
                    _ => x.clamp(0.0, units.len() as f64) as usize,
                };
                let mut start = limit(number(0, 0.0)?);
                let mut end = limit(number(1, f64::INFINITY)?);
                if name == "substring" && end < start {
                    std::mem::swap(&mut start, &mut end);
                }
                return self.units(&units[start..end.max(start)]);
            }
            "at" => {
                let units = units();
                let i = number(0, 0.0)?;
                let i = if i < 0.0 { i + units.len() as f64 } else { i };
                if i < 0.0 || i >= units.len() as f64 {
                    return Ok(V::Undefined);
                }
                return self.units(&[units[i as usize]]);
            }
            "charCodeAt" => {
                let unit = units().get(number(0, 0.0)? as usize).copied();
                V::Num(unit.map_or(f64::NAN, f64::from))
            }
            "codePointAt" => {
                let units = units();
                let i = number(0, 0.0)?.max(0.0) as usize;
                let rest = units.get(i..).unwrap_or_default().iter().copied();
                match char::decode_utf16(rest).next() {
                    None => V::Undefined,
                    Some(Ok(c)) => V::Num(f64::from(c as u32)),
                    Some(Err(half)) => V::Num(f64::from(half.unpaired_surrogate())),
                }
            }
            "padStart" | "padEnd" => {
                let fill = if args.len() > 1 { text(1)? } else { " ".into() };
                let missing = number(0, 0.0)? - own.encode_utf16().count() as f64;
                if !fill.is_ascii() || missing > 10_000.0 {
                    return asks("filling a text with something unusual");
                }
                let missing = missing.max(0.0) as usize;
                let fill: String = fill.chars().cycle().take(missing).collect();
                V::str(match name {
                    "padStart" => fill + own,
                    _ => own.to_owned() + &fill,
                })
            }
            "repeat" => {
                let count = number(0, 0.0)?;
                if !(0.0..1e6).contains(&count) {
                    return asks("a very long text");
                }
                V::str(own.repeat(count as usize))
            }
            "match" => {
                let regex = Symbol::new(&format!("/{}/", text(0)?));
                return self.with_regex(own, name, regex, &[]);
            }
            "split" => {
                let between = text(0)?;
                let parts: Vec<V<'a>> = if args.len() != 1 {
                    return asks("splitting a text in another way");
                } else if between.is_empty() {
                    let units = units();
                    let each = units.iter().map(|unit| self.units(&[*unit]));
                    each.collect::<Result<'a, _>>()?
                } else {
                    own.split(&*between).map(V::str).collect()
                };
                V::list(parts)
            }
            "replace" | "replaceAll" => {
                let (part, new) = (text(0)?, args.get(1).unwrap_or(&V::Undefined));
                let new = if !new.is_function() {
                    self.text(new)?
                } else if own.contains(&*part) {
                    // The runtime's functions give the same for all places.
                    self.text(&self.call(new, vec![V::str(&*part)])?)?
                } else {
                    return Ok(V::str(own));
                };
                if !args.get(1).is_some_and(V::is_function) && new.contains('$') {
                    return asks("replacing in a text in another way");
                }
                V::str(match name {
                    "replace" => own.replacen(&*part, &new, 1),
                    _ => own.replace(&*part, &new),
                })
            }
            _ => return asks(format!("`{name}` of a text")),
        })
    }

    pub fn regex_method(&self, own: Symbol, name: &str, args: &[V<'a>]) -> Result<'a> {
        let of = regex(own)?;
        let text = self.text(args.first().unwrap_or(&V::Undefined))?;
        // Those go on where the last call ended.
        if of.is_for_all() {
            return asks(format!("`{name}` with the flag `g`"));
        }
        let chars: Vec<char> = text.chars().collect();
        let found = of.find(&chars, 0);
        Ok(match name {
            "test" => V::Bool(found.is_some()),
            "exec" => match found {
                Some(found) => self.found(&chars, &found)?,
                None => V::Null,
            },
            _ => return asks(format!("`{name}` of a regular expression")),
        })
    }

    /// A match, as a list of the texts of its groups.
    fn found(&self, text: &[char], found: &Found) -> Result<'a> {
        let part = |part: &Option<(usize, usize)>| match part {
            Some((start, end)) => V::str(text[*start..*end].iter().collect::<String>()),
            None => V::Undefined,
        };
        let list = V::list(found.iter().map(part).collect());
        let start = found[0].map_or(0, |(start, _)| start);
        let index = text[..start].iter().map(|c| c.len_utf16()).sum();
        self.set_at(&list, &V::str("index"), V::int(index))?;
        Ok(list)
    }

    /// The methods of a text that take a regular expression.
    fn with_regex(&self, own: &str, name: &str, with: Symbol, args: &[V<'a>]) -> Result<'a> {
        let of = regex(with)?;
        let text: Vec<char> = own.chars().collect();
        let part = |start: usize, end: usize| V::str(text[start..end].iter().collect::<String>());
        Ok(match name {
            "match" if !of.is_for_all() => return self.regex_method(with, "exec", &[V::str(own)]),
            "match" => {
                let all = of.find_all(&text);
                let all = all
                    .iter()
                    .map(|found| found[0].map_or(V::Undefined, |(a, b)| part(a, b)));
                let all: Vec<V<'a>> = all.collect();
                if all.is_empty() {
                    V::Null
                } else {
                    V::list(all)
                }
            }
            "matchAll" => {
                let all = of.find_all(&text);
                let all = all.iter().map(|found| self.found(&text, found));
                V::list(all.collect::<Result<'a, _>>()?)
            }
            "split" if args.is_empty() => {
                let (mut parts, mut from) = (Vec::new(), 0);
                for found in of.find_all(&text) {
                    let (start, end) = found[0].unwrap_or_default();
                    // Nothing at the edges parts nothing.
                    if start == end && (start == from || start == text.len()) {
                        continue;
                    }
                    parts.push(part(from, start));
                    let groups = found[1..].iter();
                    parts.extend(
                        groups.map(|group| group.map_or(V::Undefined, |(a, b)| part(a, b))),
                    );
                    from = end;
                }
                parts.push(part(from, text.len()));
                V::list(parts)
            }
            "replace" | "replaceAll" => {
                let all = match of.is_for_all() {
                    true => of.find_all(&text),
                    false => of.find(&text, 0).into_iter().collect(),
                };
                let (mut out, mut from) = (String::new(), 0);
                let new = args.first().cloned().unwrap_or(V::Undefined);
                for found in all {
                    let (start, end) = found[0].unwrap_or_default();
                    out.extend(&text[from..start]);
                    from = end;
                    if new.is_function() {
                        let mut args = self.items(&self.found(&text, &found)?)?;
                        args.push(V::int(text[..start].iter().map(|c| c.len_utf16()).sum()));
                        args.push(V::str(own));
                        out.push_str(&self.text(&self.call(&new, args)?)?);
                        continue;
                    }
                    let new = self.text(&new)?;
                    let mut rest = new.chars().peekable();
                    while let Some(c) = rest.next() {
                        let group = match (c, rest.peek()) {
                            ('$', Some('&')) => 0,
                            ('$', Some(digit @ '1'..='9')) => *digit as usize - '0' as usize,
                            ('$', Some('$' | '`' | '\'' | '0')) => {
                                return asks("replacing in a text in another way");
                            }
                            _ => {
                                out.push(c);
                                continue;
                            }
                        };
                        rest.next();
                        if let Some((start, end)) = found.get(group).copied().flatten() {
                            out.extend(&text[start..end]);
                        }
                    }
                }
                out.extend(&text[from..]);
                V::str(out)
            }
            _ => return asks(format!("`{name}` with a regular expression")),
        })
    }

    pub fn number_method(&self, x: f64, name: &str, args: &[V<'a>]) -> Result<'a> {
        let first = args.first().map(|v| self.number(v)).transpose()?;
        Ok(match (name, first) {
            ("toString", None | Some(10.0)) => V::str(number_text(x)),
            ("toString", Some(base)) => {
                if x.fract() != 0.0 || x.abs() > 9_007_199_254_740_992.0 {
                    return asks("a number in another base");
                }
                let mut digits = Vec::new();
                let (mut rest, base) = (x.abs() as u64, base as u64);
                loop {
                    let digit = char::from_digit((rest % base) as u32, base as u32);
                    digits.push(digit.expect("a base up to 36"));
                    rest /= base;
                    if rest == 0 {
                        break;
                    }
                }
                digits.extend((x < 0.0).then_some('-'));
                V::str(digits.iter().rev().collect::<String>())
            }
            ("toFixed", places) => V::str(fixed(x, places.unwrap_or(0.0) as usize)),
            _ => return asks(format!("`{name}` of a number")),
        })
    }
}
