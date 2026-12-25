//! Values as they are written in a program, in the form in which they are sent.

use mosaic_base::FileId;
use mosaic_base::json::Json;
use mosaic_syntax::ast::{
    ArgKind, Call, Expr, ExprKind, Number, NumberValue, StrPart, UnaryOp, Unit,
};
use mosaic_syntax::parse_expr;

/// Reads `.mine`, `50%`, `"Milk"` or `Item(name: "Milk", done: true)`, and JSON as it is. The type isn't known here, so whether it fits is
/// said by the program.
///
/// # Errors
/// Says what isn't a value.
pub fn read_value(text: &str) -> Result<Json, String> {
    if let Ok(json) = Json::parse(text) {
        return Ok(json);
    }
    let (value, problems) = parse_expr(FileId::default(), text);
    match problems.first() {
        Some(problem) => Err(format!("`{text}` isn't a value: {}", problem.message)),
        None => json(&value),
    }
}

fn json(value: &Expr) -> Result<Json, String> {
    Ok(match &value.kind {
        ExprKind::Number(number) => Json::Num(stored(*number)),
        ExprKind::Unary(UnaryOp::Neg, inner) => match json(inner)? {
            Json::Num(number) => Json::Num(-number),
            _ => return Err("only a number can have a `-`".to_owned()),
        },
        ExprKind::Bool(is) => Json::Bool(*is),
        ExprKind::None => Json::Null,
        ExprKind::Char(c) => Json::Str(c.to_string()),
        ExprKind::Str(parts) => Json::Str(text(parts)?),
        ExprKind::Color(color) => Json::Str(match color & 0xff {
            0xff => format!("#{:06x}", color >> 8),
            _ => format!("#{color:08x}"),
        }),
        ExprKind::Paren(inner) => json(inner)?,
        ExprKind::List(items) | ExprKind::Tuple(items) => {
            Json::Arr(items.iter().map(json).collect::<Result<_, _>>()?)
        }
        ExprKind::Map(entries) => {
            let entry = |(key, value): &(Expr, Expr)| Ok((self::key(key)?, json(value)?));
            Json::Obj(entries.iter().map(entry).collect::<Result<_, String>>()?)
        }
        // `.mine` and `Filter.mine`
        ExprKind::Implied(case) => case.name.as_str().into(),
        ExprKind::Member { object, name, .. } if matches!(object.kind, ExprKind::Name(_)) => {
            name.name.as_str().into()
        }
        ExprKind::Call(call) => made(call)?,
        ExprKind::Name(name) => {
            return Err(format!(
                "`{name}` isn't a value. A text needs quotes: `\"{name}\"`"
            ));
        }
        _ => return Err("this isn't a value but has to be computed".to_owned()),
    })
}

/// The number that a dimension is stored as.
#[allow(clippy::cast_precision_loss, reason = "JSON has no larger numbers")]
fn stored(Number { value, unit }: Number) -> f64 {
    let value = match value {
        NumberValue::Int(value) => value as f64,
        NumberValue::Float(value) => value,
    };
    value
        * match unit {
            None | Some(Unit::Px | Unit::Fr | Unit::Deg | Unit::Ms | Unit::Times | Unit::B) => 1.0,
            Some(Unit::S | Unit::Kb) => 1000.0,
            Some(Unit::Min) => 60_000.0,
            Some(Unit::H) => 3_600_000.0,
            Some(Unit::Percent) => 0.01,
            Some(Unit::Mb) => 1_000_000.0,
            Some(Unit::Gb) => 1_000_000_000.0,
        }
}

fn text(parts: &[StrPart]) -> Result<String, String> {
    let parts = parts.iter().map(|part| match part {
        StrPart::Text(text) => Ok(text.as_str()),
        StrPart::Expr(_) => Err("a text with `$` in it has to be computed. Write `\\$`".to_owned()),
    });
    parts.collect()
}

/// The key of a map, which is always a text in JSON.
fn key(key: &Expr) -> Result<String, String> {
    match json(key)? {
        Json::Str(text) => Ok(text),
        Json::Num(number) => Ok(Json::Num(number).to_string()),
        _ => Err("a key is a text, a number or a case without parts".to_owned()),
    }
}

/// `Item(name: "Milk")`, `.failed("offline")` or `Set([1, 2])`.
fn made(call: &Call) -> Result<Json, String> {
    let mut parts = Vec::new();
    for arg in call.args.iter().flatten() {
        let ArgKind::Value { name, value, .. } = &arg.kind else {
            return Err("only values can stand in the parentheses".to_owned());
        };
        parts.push((name.as_ref().map(|name| name.name), json(value)?));
    }
    let case = match &call.callee.kind {
        ExprKind::Implied(case) => case.name,
        ExprKind::Member { name, .. } => name.name,
        ExprKind::Name(name) if matches!(name.as_str(), "Set" | "some") => {
            let one = parts.pop().map(|(_, value)| value);
            return one.ok_or_else(|| format!("`{name}` needs something in its parentheses"));
        }
        ExprKind::Name(name) => {
            let fields = parts.into_iter().map(|(field, value)| match field {
                Some(field) => Ok((field.to_string(), value)),
                None => Err(format!(
                    "each field of `{name}` needs its name: `{name}(field: …)`"
                )),
            });
            return Ok(Json::Obj(fields.collect::<Result<_, _>>()?));
        }
        _ => return Err("this isn't a value but has to be computed".to_owned()),
    };
    let payload = match &mut parts[..] {
        [] => return Ok(case.as_str().into()),
        [(None, only)] => std::mem::take(only),
        _ => {
            let named = parts.into_iter().enumerate();
            let named = named.map(|(at, (name, value))| {
                let name = name.map_or_else(|| at.to_string(), |name| name.to_string());
                (name, value)
            });
            Json::Obj(named.collect())
        }
    };
    Ok(Json::Obj(vec![(case.to_string(), payload)]))
}

#[cfg(test)]
mod tests {
    use super::read_value;

    #[test]
    fn values_are_read_as_they_are_written() {
        for (text, expected) in [
            ("3", "3"),
            ("-1.5", "-1.5"),
            ("true", "true"),
            ("none", "null"),
            ("null", "null"),
            ("\"a b\"", "\"a b\""),
            ("'c'", "\"c\""),
            (".mine", "\"mine\""),
            ("Filter.mine", "\"mine\""),
            ("50%", "0.5"),
            ("2s", "2000"),
            ("12px", "12"),
            ("#ff8800", "\"#ff8800\""),
            ("[1, 2]", "[1,2]"),
            ("(1, \"a\")", "[1,\"a\"]"),
            ("Set([.a, .b])", "[\"a\",\"b\"]"),
            ("[\"a\": 1, \"b\": none]", "{\"a\":1,\"b\":null}"),
            ("[:]", "{}"),
            (".failed(\"offline\")", "{\"failed\":\"offline\"}"),
            (".at(x: 1, y: 2)", "{\"at\":{\"x\":1,\"y\":2}}"),
            (".at(1, 2)", "{\"at\":{\"0\":1,\"1\":2}}"),
            (
                "Item(name: \"Milk\", tags: [.new], done: true)",
                "{\"name\":\"Milk\",\"tags\":[\"new\"],\"done\":true}",
            ),
            ("{\"name\": \"Milk\"}", "{\"name\":\"Milk\"}"),
        ] {
            let read = read_value(text).map(|json| json.to_string());
            assert_eq!(read.as_deref(), Ok(expected), "{text}");
        }
    }

    #[test]
    fn what_is_no_value_says_so() {
        for (text, expected) in [
            ("Ana", "A text needs quotes: `\"Ana\"`"),
            ("1 + 2", "has to be computed"),
            ("\"a $b\" + 1", "has to be computed"),
            ("Item(\"Milk\")", "needs its name"),
            ("(", "isn't a value"),
        ] {
            let why = read_value(text).expect_err(text);
            assert!(why.contains(expected), "{text}: {why}");
        }
    }
}
