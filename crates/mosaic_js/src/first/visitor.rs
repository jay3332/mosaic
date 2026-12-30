//! What isn't known before somebody looks at the page.
//!
//! Most of it gets a likely value here, and a condition in the page: whoever it isn't right for gets an empty page, which the script fills. So the first visit
//! of somebody with an English browser and a wide window has everything at once, and nobody sees something wrong. There are no likely values for the time and for sizes of texts:
//! see [`super::left_out`].

use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_base::json::Json;

use super::run::{Browser, Result, Stop, Wait, asks};
use super::value::{Kind, V, number_text};
use crate::js::tree::{Binary, Unary};

/// Something about the visitor, or what was worked out from it.
pub(super) struct Secret<'a> {
    /// What it is about, for people.
    pub what: &'static str,
    /// The JavaScript that tells it.
    code: String,
    /// What it is here. Without this it can be kept, but not looked at.
    likely: Option<V<'a>>,
}

/// How many conditions a page may have. Who asks for more asks for each of many places.
const MOST: usize = 12;

/// The window of the first screen.
const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 800.0;

const TIME: &str = "the time";
/// What nobody knows without the fonts of the visitor.
const ROOM: &str = "how large a text is";
/// What dates ask for.
pub(super) const DAY: &str = "what day it is";

fn secret<'a>(what: &'static str, code: &str, likely: Option<V<'a>>) -> V<'a> {
    let code = code.to_owned();
    V::object(Kind::Secret(Secret { what, code, likely }))
}

/// `innerWidth`
pub(super) fn width<'a>() -> V<'a> {
    let likely = Some(V::Num(WIDTH));
    secret("the width of the window", "innerWidth", likely)
}

/// `innerHeight`
pub(super) fn height<'a>() -> V<'a> {
    let likely = Some(V::Num(HEIGHT));
    secret("the height of the window", "innerHeight", likely)
}

/// `performance.now()`, `Date.now()`
pub(super) fn time<'a>() -> V<'a> {
    unknown(TIME)
}

/// A value that only the browser knows.
pub(super) fn unknown<'a>(what: &'static str) -> V<'a> {
    secret(what, "", None)
}

/// What such a value is about.
pub(super) fn unknown_about(v: &V<'_>) -> Option<&'static str> {
    match v.kind() {
        Some(Kind::Secret(secret)) if secret.likely.is_none() => Some(secret.what),
        _ => None,
    }
}

/// Whether a page that has nothing because of this could have all but the places that depend on it.
pub fn can_be_left_out(wait: &Wait) -> bool {
    [TIME, DAY, ROOM].contains(&wait.what.as_str())
}

/// `matchMedia(query).matches`
pub(super) fn matches<'a>(query: &str) -> V<'a> {
    if query.contains("prefers-color-scheme:dark") {
        // Colors know how to be both, so this is more than a guess.
        return V::either(V::Bool(false), V::Bool(true));
    }
    let code = format!("matchMedia({}).matches", quoted(query));
    secret("what the visitor prefers", &code, Some(V::Bool(false)))
}

fn quoted(text: &str) -> String {
    Json::Str(text.to_owned()).to_string()
}

/// How JavaScript writes a simple value.
fn code_of(v: &V) -> Option<String> {
    Some(match v {
        V::Undefined => "void 0".to_owned(),
        V::Null => "null".to_owned(),
        V::Bool(b) => b.to_string(),
        V::Num(x) if *x < 0.0 => format!("({})", number_text(*x)),
        V::Num(x) => number_text(*x),
        V::Str(text) => quoted(text),
        V::Big(_) => return None,
        V::Obj(_) => match v.kind() {
            Some(Kind::Secret(secret)) => secret.likely.is_some().then(|| secret.code.clone())?,
            _ => return None,
        },
    })
}

fn sign_of(op: Binary) -> Option<&'static str> {
    Some(match op {
        Binary::Add => "+",
        Binary::Sub => "-",
        Binary::Mul => "*",
        Binary::Div => "/",
        Binary::Lt => "<",
        Binary::Le => "<=",
        Binary::Gt => ">",
        Binary::Ge => ">=",
        Binary::Eq => "===",
        Binary::Ne => "!==",
        _ => return None,
    })
}

impl<'a> Browser<'a> {
    /// Something that only the browser knows is needed.
    pub fn not_known<T>(&self, what: &'static str) -> Result<'a, T> {
        if self.leaves_out {
            self.was_unsure.set(true);
            Err(Stop::Unknown(what, self.here(what).at))
        } else {
            asks(what)
        }
    }

    /// For what would take a value that isn't known for an object.
    pub fn all_known(&self, values: &[V<'a>]) -> Result<'a, ()> {
        match values.iter().find_map(unknown_about) {
            Some(what) if self.leaves_out => self.not_known(what),
            _ => Ok(()),
        }
    }

    /// The page is only right where this JavaScript is true.
    pub fn assume(&self, condition: String, what: &'static str) -> Result<'a, ()> {
        let mut assumed = self.assumed.borrow_mut();
        if !assumed.contains(&condition) {
            if assumed.len() == MOST {
                return asks("too much about the visitor");
            }
            assumed.push(condition);
            self.about.borrow_mut().push(self.here(what));
        }
        Ok(())
    }

    /// The value that it has here, as far as anything can be said about it.
    pub fn seen(&self, v: &V<'a>) -> Result<'a> {
        match v.kind() {
            Some(Kind::Either(light, _)) => {
                let is_light = "!matchMedia('(prefers-color-scheme:dark)').matches".to_owned();
                self.assume(is_light, "whether the visitor likes it dark")?;
                self.seen(light)
            }
            Some(Kind::Secret(secret)) => {
                let Some(likely) = &secret.likely else {
                    return self.not_known(secret.what);
                };
                // Numbers are only right for windows of exactly this size.
                let condition = match likely {
                    V::Bool(true) => secret.code.clone(),
                    V::Bool(false) => {
                        // `(!code)` was put together by `unary_secret`.
                        let code = secret.code.strip_prefix("(!");
                        let code = code.and_then(|code| code.strip_suffix(')'));
                        code.map_or_else(|| format!("!{}", secret.code), str::to_owned)
                    }
                    _ => return asks(secret.what),
                };
                self.assume(condition, secret.what)?;
                Ok(likely.clone())
            }
            _ => Ok(v.clone()),
        }
    }

    /// An operator with a value that isn't known.
    pub fn binary_secret(&self, op: Binary, a: &V<'a>, b: &V<'a>) -> Result<'a> {
        for (one, is_first) in [(a, true), (b, false)] {
            if let Some(Kind::Either(light, dark)) = one.kind() {
                let with = |v| {
                    if is_first {
                        self.binary(op, v, b)
                    } else {
                        self.binary(op, a, v)
                    }
                };
                return Ok(V::either(with(light)?, with(dark)?));
            }
        }
        let secrets = [a, b].into_iter().filter_map(|v| match v.kind() {
            Some(Kind::Secret(secret)) => Some(secret),
            _ => None,
        });
        let mut what = "";
        for secret in secrets {
            what = secret.what;
            if secret.likely.is_none() {
                return Ok(unknown(what));
            }
        }
        // It is never the same as a value of another kind, such as the one that a variable has at first.
        let kind = |v: &V<'a>| match v.kind() {
            Some(Kind::Secret(secret)) => secret.likely.as_ref().map_or("", V::type_name),
            _ => v.type_name(),
        };
        if matches!(op, Binary::Eq | Binary::Ne) && kind(a) != kind(b) {
            return Ok(V::Bool(op == Binary::Ne));
        }
        let (Some(sign), Some(left), Some(right)) = (sign_of(op), code_of(a), code_of(b)) else {
            return asks(what);
        };
        let plain = |v: &V<'a>| match v.kind() {
            Some(Kind::Secret(secret)) => secret.likely.clone().unwrap_or(V::Undefined),
            _ => v.clone(),
        };
        let likely = self.binary(op, &plain(a), &plain(b))?;
        Ok(secret(
            what,
            &format!("({left}{sign}{right})"),
            Some(likely),
        ))
    }

    pub fn unary_secret(&self, op: Unary, v: &V<'a>) -> Result<'a> {
        match v.kind() {
            Some(Kind::Either(light, dark)) => {
                let light = self.unary_of(op, light)?;
                Ok(V::either(light, self.unary_of(op, dark)?))
            }
            Some(Kind::Secret(of)) => {
                let Some(likely) = &of.likely else {
                    return Ok(unknown(of.what));
                };
                let sign = match op {
                    Unary::Not => "!",
                    Unary::Neg => "-",
                    Unary::Plus => "+",
                    _ => return self.unary_of(op, likely),
                };
                let likely = self.unary_of(op, likely)?;
                Ok(secret(
                    of.what,
                    &format!("({sign}{})", of.code),
                    Some(likely),
                ))
            }
            _ => unreachable!("only those are secret"),
        }
    }

    /// `Math.max(innerWidth, 300)`
    pub fn math_secret(&self, name: &str, args: &[V<'a>]) -> Result<'a> {
        // Such as a color of the theme that is mixed with another.
        if args
            .iter()
            .any(|arg| matches!(arg.kind(), Some(Kind::Either(..))))
        {
            let with = |is_light: bool| {
                let args = args.iter().map(|arg| match arg.kind() {
                    Some(Kind::Either(light, _)) if is_light => light.clone(),
                    Some(Kind::Either(_, dark)) => dark.clone(),
                    _ => arg.clone(),
                });
                self.standard("Math", name, &args.collect::<Vec<_>>())
            };
            return Ok(V::either(with(true)?, with(false)?));
        }
        let mut what = "";
        let (mut codes, mut likely) = (Vec::new(), Vec::new());
        for arg in args {
            let value = match arg.kind() {
                Some(Kind::Secret(of)) => {
                    what = of.what;
                    match &of.likely {
                        Some(likely) => likely.clone(),
                        None => return Ok(unknown(what)),
                    }
                }
                _ => arg.clone(),
            };
            codes.push(code_of(arg).or_else(|| code_of(&value)).unwrap_or_default());
            likely.push(value);
        }
        let likely = self.standard("Math", name, &likely)?;
        let code = format!("Math.{name}({})", codes.join(","));
        Ok(secret(what, &code, Some(likely)))
    }

    /// What `lookAround` in env.js does for the first time. It compares with what was there before, which is never the same.
    pub fn look_around(&self) -> Result<'a> {
        let around = self.named("around")?;
        // A program that asks for nothing of its theme doesn't have it.
        if self.runtime("ownTheme").is_some() {
            let of = self.get(&self.named("ownTheme")?, Symbol::new("_of"))?;
            if !of.is_nothing() {
                return asks("a theme that changes");
            }
        }
        let dark = self.call(&self.named("isDark")?, Vec::new())?;
        let less = matches("(prefers-reduced-motion:reduce)");
        let facts = [
            ("_width", width()),
            ("_height", height()),
            ("_dark", dark),
            ("_less", less),
        ];
        for (name, value) in facts {
            self.set_at(&around, &V::str(name), value)?;
        }
        Ok(V::Undefined)
    }

    /// What `textSize` in ruler.js gives, and whether there is something to measure with.
    pub fn measured(&self) -> Result<'a> {
        if self.leaves_out {
            self.was_unsure.set(true);
            Ok(unknown(ROOM))
        } else {
            asks(ROOM)
        }
    }

    /// What `lookOut` in env.js gives: the window is in front.
    pub fn look_out(&self) -> Result<'a> {
        let is_in_front = "!document.hidden&&document.hasFocus()".to_owned();
        self.assume(is_in_front, "whether the page is in front")?;
        self.named("sight")
    }

    /// What the browser tells about languages, the device and what is stored.
    pub fn navigator(&self, name: &str) -> Result<'a> {
        Ok(match name {
            "language" | "languages" => {
                let english = "/^en-US(,en)?$/.test(navigator.languages)".to_owned();
                self.assume(english, "the languages of the visitor")?;
                let first = V::str("en-US");
                if name == "language" {
                    first
                } else {
                    V::list(vec![first, V::str("en")])
                }
            }
            // Only `isApple` in event.js looks at it.
            "platform" => {
                let others = "!/Mac|iP/.test(navigator.platform)".to_owned();
                self.assume(others, "the system of the visitor")?;
                V::str("")
            }
            // Which keys there are is told later, if ever.
            "keyboard" => V::Undefined,
            _ => return asks(format!("`navigator.{name}`")),
        })
    }

    /// `localStorage.getItem(key)`: somebody who comes for the first time.
    pub fn stored(&self, key: &Rc<str>) -> Result<'a> {
        let nothing = format!("localStorage.getItem({})===null", quoted(key));
        self.assume(nothing, "what the browser has stored")?;
        Ok(V::Null)
    }
}
