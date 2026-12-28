//! `json.encode` and `json.decode` against the table in chapter 4 of the specification.

use mosaic_base::Symbol;
use mosaic_ir::const_intrinsics::JsonNames;

use super::*;
use crate::json::{decode, encode};

/// A program with types to read and write.
pub(super) struct Types {
    library: Library,
    names: Vec<(&'static str, TyId)>,
}

impl Types {
    pub(super) fn new() -> Self {
        let mut b = Builder::new();
        let [int, string, float] = [b.ty(Ty::Int(IntTy::I32)), b.ty(Ty::Str), b.ty(Ty::Float)];
        let optional_int = b.optional(int);
        let track = b.strukt(
            "Track",
            &[],
            &[
                ("title", string),
                ("price", float),
                ("rating", optional_int),
            ],
        );
        let track = b.struct_ty(track);
        let tracks = b.list(track);
        let album = b.strukt("Album", &[], &[("name", string), ("items", tracks)]);
        let album = b.struct_ty(album);
        let suit = b.enumeration("Suit", &[], &[("hearts", &[]), ("spades", &[])]);
        let suit = b.enum_ty(suit);
        let shape = b.enumeration(
            "Shape",
            &[],
            &[
                ("none", &[]),
                ("circle", &[float]),
                ("rect", &[float, optional_int]),
                ("named", &[float, string]),
                ("tagged", &[string]),
            ],
        );
        let cases = &mut b.program.enums[shape].cases;
        cases[3].payload[0].0 = Some(Symbol::new("size"));
        cases[3].payload[1].0 = Some(Symbol::new("name"));
        cases[4].payload[0].0 = Some(Symbol::new("tag"));
        let shape = b.enum_ty(shape);
        let nested = b.strukt("Tree", &[], &[]);
        let tree = b.struct_ty(nested);
        let trees = b.list(tree);
        b.program.structs[nested].fields.push(mosaic_ir::Field {
            name: Symbol::new("kids"),
            ty: trees,
            default: None,
            has_other_default: false,
            is_private: false,
        });
        let mut names = vec![
            ("Track", track),
            ("Album", album),
            ("Suit", suit),
            ("Shape", shape),
            ("Tree", tree),
        ];
        for (name, ty) in [
            ("bool", Ty::Bool),
            ("int", Ty::Int(IntTy::I32)),
            ("int64", Ty::Int(IntTy::I64)),
            ("uint8", Ty::Int(IntTy::U8)),
            ("uint64", Ty::Int(IntTy::U64)),
            ("float", Ty::Float),
            ("float32", Ty::Float32),
            ("Duration", Ty::Dim(Dim::Duration)),
            ("Ratio", Ty::Dim(Dim::Ratio)),
            ("ByteSize", Ty::Dim(Dim::Bytes)),
            ("char", Ty::Char),
            ("string", Ty::Str),
            ("Color", Ty::Color),
            ("int?", Ty::Optional(int)),
            ("int??", Ty::Optional(optional_int)),
            ("(int, string)", Ty::Tuple(vec![int, string])),
            ("List<int>", Ty::List(int)),
            ("Set<int>", Ty::Set(int)),
            ("Map<string, int>", Ty::Map(string, int)),
            ("Map<string, int?>", Ty::Map(string, optional_int)),
            ("Map<int, string>", Ty::Map(int, string)),
            ("Map<Suit, int>", Ty::Map(suit, int)),
        ] {
            names.push((name, b.ty(ty)));
        }
        let bytes = Ty::List(names.iter().find(|(name, _)| *name == "uint8").unwrap().1);
        names.push(("Bytes", b.ty(bytes)));
        b.func("main", &[], int, |_| mosaic_ir::builder::int(0));
        Self {
            library: Library::new(b.finish()),
            names,
        }
    }

    pub(super) fn ty(&self, name: &str) -> TyId {
        self.names
            .iter()
            .find(|(known, _)| *known == name)
            .expect("a type that was declared")
            .1
    }

    pub(super) fn cx<R>(&mut self, f: impl FnOnce(&mut Cx<'_>) -> R) -> R {
        let runtime = &mut self.library.runtime;
        f(&mut Cx {
            runtime,
            outside: Outside::Nothing,
            scope: None,
            func: FuncId(0),
            span: Span::default(),
        })
    }

    pub(super) fn write(&mut self, ty: &str, value: &Value, pretty: bool) -> String {
        let ty = self.ty(ty);
        self.cx(|cx| encode(cx, ty, value, pretty, JsonNames::Same))
            .unwrap()
            .as_str()
            .to_string()
    }

    fn read(&mut self, ty: &str, text: &str) -> Value {
        let ty = self.ty(ty);
        self.cx(|cx| decode(cx, ty, text, JsonNames::Same)).unwrap()
    }

    /// Path and message of the error.
    fn error(&mut self, ty: &str, text: &str) -> (String, String) {
        let result = self.read(ty, text);
        assert_eq!(result.as_case(), 1, "{text} was read as {result:?}");
        let error = result.as_payload()[0].as_struct();
        (error[1].as_str().to_string(), error[0].as_str().to_string())
    }
}

fn map(entries: &[(Value, Value)]) -> Value {
    let mut map = Map::default();
    for (key, value) in entries {
        map.insert(key.clone(), value.clone());
    }
    map.into()
}

fn case(n: u32, payload: Vec<Value>) -> Value {
    Value::Enum(n, payload.into())
}

pub(super) fn track(title: &str, price: f64, rating: Value) -> Value {
    Value::structure([title.into(), price.into(), rating])
}

#[test]
fn both_ways() {
    let int = Value::Int;
    let mut types = Types::new();
    let set = |values: &[i64]| Value::from(values.iter().map(|v| int(*v)).collect::<Set>());
    for (ty, value, text) in [
        ("bool", true.into(), "true"),
        ("int", int(-7), "-7"),
        ("int64", int(i64::MIN), "-9223372036854775808"),
        ("uint64", Value::UInt64(u64::MAX), "18446744073709551615"),
        ("float", 0.1.into(), "0.1"),
        ("float", 2.0.into(), "2"),
        ("Duration", 300.0.into(), "300"),
        ("Ratio", 0.5.into(), "0.5"),
        ("ByteSize", int(1024), "1024"),
        ("char", 'é'.into(), "\"é\""),
        (
            "string",
            "a\"b\\c\n\r\t\u{1}\u{8}\u{1f}/\u{7f}é😀".into(),
            "\"a\\\"b\\\\c\\n\\r\\t\\u0001\\u0008\\u001f/\u{7f}é😀\"",
        ),
        ("Color", Value::Color(0xff80_00ff), "\"#ff8000\""),
        ("Color", Value::Color(0xff80_0080), "\"#ff800080\""),
        ("int?", Value::None, "null"),
        ("int?", int(3), "3"),
        ("int??", int(3), "3"),
        (
            "(int, string)",
            Value::structure([int(1), "x".into()]),
            "[1,\"x\"]",
        ),
        ("List<int>", ints(&[]), "[]"),
        ("List<int>", ints(&[1, 2]), "[1,2]"),
        ("Bytes", Value::bytes(vec![0, 255]), "[0,255]"),
        ("Set<int>", set(&[3, 1]), "[3,1]"),
        ("Map<string, int>", map(&[]), "{}"),
        (
            "Map<string, int>",
            map(&[
                ("2".into(), int(1)),
                ("a b".into(), int(2)),
                ("1".into(), int(3)),
            ]),
            "{\"2\":1,\"a b\":2,\"1\":3}",
        ),
        (
            "Map<string, int?>",
            map(&[("a".into(), Value::None), ("b".into(), int(1))]),
            "{\"a\":null,\"b\":1}",
        ),
        (
            "Map<int, string>",
            map(&[(int(-5), "x".into()), (int(4), "y".into())]),
            "{\"-5\":\"x\",\"4\":\"y\"}",
        ),
        (
            "Map<Suit, int>",
            map(&[(case(1, vec![]), int(1))]),
            "{\"spades\":1}",
        ),
        (
            "Track",
            track("A", 1.5, Value::None),
            "{\"title\":\"A\",\"price\":1.5}",
        ),
        (
            "Track",
            track("A", 1.5, int(4)),
            "{\"title\":\"A\",\"price\":1.5,\"rating\":4}",
        ),
        ("Suit", case(0, vec![]), "\"hearts\""),
        ("Shape", case(0, vec![]), "\"none\""),
        ("Shape", case(1, vec![2.5.into()]), "{\"circle\":2.5}"),
        (
            "Shape",
            case(2, vec![2.5.into(), int(1)]),
            "{\"rect\":{\"0\":2.5,\"1\":1}}",
        ),
        (
            "Shape",
            case(2, vec![2.5.into(), Value::None]),
            "{\"rect\":{\"0\":2.5,\"1\":null}}",
        ),
        (
            "Shape",
            case(3, vec![2.5.into(), "n".into()]),
            "{\"named\":{\"size\":2.5,\"name\":\"n\"}}",
        ),
        (
            "Shape",
            case(4, vec!["t".into()]),
            "{\"tagged\":{\"tag\":\"t\"}}",
        ),
    ] {
        assert_eq!(types.write(ty, &value, false), text);
        assert_eq!(types.read(ty, text), Value::ok(value.clone()), "{text}");
        // The same with line breaks.
        let pretty = types.write(ty, &value, true);
        assert_eq!(types.read(ty, &pretty), Value::ok(value), "{pretty}");
    }
}

#[test]
fn some_values_come_back_as_others() {
    let mut types = Types::new();
    let some_none = Value::some(Value::None);
    assert_eq!(types.write("int??", &some_none, false), "null");
    assert_eq!(types.read("int??", "null"), Value::ok(Value::None));
    assert_eq!(
        types.write("float", &f64::NEG_INFINITY.into(), false),
        "null"
    );
    assert_eq!(
        types.read("float32", "0.1"),
        Value::ok(f64::from(0.1_f32).into())
    );
}

#[test]
fn with_line_breaks() {
    let mut types = Types::new();
    let album = Value::structure(["B".into(), vec![track("A", 1.5, Value::Int(4))].into()]);
    let text = r#"{
  "name": "B",
  "items": [
    {
      "title": "A",
      "price": 1.5,
      "rating": 4
    }
  ]
}"#;
    assert_eq!(types.write("Album", &album, true), text);
    let empty = Value::structure(["B".into(), ints(&[])]);
    assert_eq!(
        types.write("Album", &empty, true),
        "{\n  \"name\": \"B\",\n  \"items\": []\n}"
    );
    assert_eq!(
        types.write("Shape", &case(1, vec![1.0.into()]), true),
        "{\n  \"circle\": 1\n}"
    );
}

#[test]
fn other_ways_to_write_the_same() {
    let mut types = Types::new();
    for (ty, text, value) in [
        ("int", " \t\r\n 1e3 ", Value::Int(1000)),
        ("int", "5.0", Value::Int(5)),
        ("int", "-0", Value::Int(0)),
        (
            "uint64",
            "1.8446744073709551615e19",
            Value::UInt64(u64::MAX),
        ),
        (
            "int64",
            "9007199254740993.0",
            Value::Int(9_007_199_254_740_993),
        ),
        ("float", "1E+2", 100.0.into()),
        ("float", "-0", (-0.0).into()),
        (
            "string",
            r#""\u0041\/\b\f\ud83d\ude00""#,
            "A/\u{8}\u{c}😀".into(),
        ),
        ("Color", "\"#F80\"", Value::Color(0xff88_00ff)),
        ("List<int>", "[ 1 , 2 ]", ints(&[1, 2])),
        // Other entries are ignored, and the last one with a key counts.
        (
            "Track",
            r#"{"x":[{}],"price":"wrong","title":"A","pri\u0063e":1,"rating":null}"#,
            track("A", 1.0, Value::None),
        ),
        (
            "Map<string, int>",
            r#"{"a":"wrong","b":2,"a":1}"#,
            map(&[("a".into(), Value::Int(1)), ("b".into(), Value::Int(2))]),
        ),
        (
            "Map<string, int?>",
            r#"{"a":1,"b":null,"a":null,"b":2}"#,
            map(&[("a".into(), Value::None), ("b".into(), Value::Int(2))]),
        ),
        (
            "Map<int, string>",
            r#"{"1":"a","01":"b"}"#,
            map(&[(Value::Int(1), "b".into())]),
        ),
        (
            "Shape",
            r#"{"rect":{"0":1}}"#,
            case(2, vec![1.0.into(), Value::None]),
        ),
        (
            "Set<int>",
            "[1,2,1]",
            Value::from([1, 2].map(Value::Int).into_iter().collect::<Set>()),
        ),
    ] {
        assert_eq!(types.read(ty, text), Value::ok(value), "{text}");
    }
}

#[test]
fn errors_say_where() {
    let mut types = Types::new();
    for (ty, text, path) in [
        ("int", "", ""),
        ("int", "5.5", ""),
        ("int", "2147483648", ""),
        ("int", "\"5\"", ""),
        ("uint8", "-1", ""),
        ("uint8", "256", ""),
        ("bool", "null", ""),
        ("float", "null", ""),
        ("Track", r#"{"title":"A","price":null}"#, "price"),
        ("char", "\"ab\"", ""),
        ("char", "\"\"", ""),
        ("Color", "\"red\"", ""),
        ("string", r#""\ud83d""#, ""),
        ("string", r#""\ude00\ud83d""#, ""),
        ("string", r#""\ud83dA""#, ""),
        ("List<int>", "[1,2,\"x\"]", "2"),
        ("Bytes", "[1,256]", "1"),
        ("(int, string)", "[1]", "1"),
        ("(int, string)", "[1,2]", "1"),
        (
            "Album",
            r#"{"name":"","items":[{"title":"","price":1},{"title":"","price":"x"}]}"#,
            "items.1.price",
        ),
        ("Album", r#"{"items":[{"title":""}]}"#, "items.0.price"),
        ("Album", r#"{"items":[]}"#, "name"),
        // The first in the order of the text, not of the declaration.
        (
            "Track",
            r#"{"rating":true,"price":true,"title":true}"#,
            "rating",
        ),
        ("Track", r#"{"price":true}"#, "price"),
        ("Suit", "\"clubs\"", ""),
        ("Suit", "{}", ""),
        ("Shape", "{}", ""),
        ("Shape", "\"circle\"", ""),
        ("Shape", "{\"none\":1}", ""),
        ("Shape", r#"{"circle":"x"}"#, "circle"),
        ("Shape", r#"{"rect":{"1":2}}"#, "rect.0"),
        ("Shape", r#"{"named":{"size":1,"name":2}}"#, "named.name"),
        ("Map<string, int>", r#"{"a.b":1,"c":"x"}"#, "c"),
        ("Map<int, string>", r#"{"1":"a","x":"b"}"#, "x"),
        ("Map<int, string>", r#"{"1":2,"x":"b"}"#, "1"),
        ("Map<Suit, int>", r#"{"clubs":1}"#, "clubs"),
    ] {
        let (found, message) = types.error(ty, text);
        assert_eq!(found, path, "{text}: {message}");
        assert!(!message.is_empty());
    }
}

#[test]
fn what_isnt_json() {
    let mut types = Types::new();
    for text in [
        "[1,]",
        "[,1]",
        "[1 2]",
        "[1",
        "]",
        "[1]]",
        "[1] 2",
        "{",
        "nul",
        "nulll",
        "True",
        "'a'",
        "+1",
        "01",
        "1.",
        ".5",
        "1e",
        "-",
        "--1",
        "0x1",
        "NaN",
        "Infinity",
        "\"a",
        "\"\n\"",
        "\"\\x\"",
        "\"\\u12g4\"",
        "\"\\u12\"",
        "{1:2}",
        "{\"a\"}",
        "{\"a\":}",
        "{\"a\":1,}",
        "{,}",
        "/**/1",
        "\u{feff}1",
        "\u{a0}1",
        "[1}",
        "{\"a\":1]",
    ] {
        let (path, message) = types.error("List<int>", text);
        assert_eq!(path, "", "{text}");
        assert!(
            message.starts_with("unexpected") || message == "the text ends too early",
            "{text}: {message}"
        );
    }
    let (_, message) = types.error("List<int>", "[1,\n  é]");
    assert_eq!(message, "unexpected 'é' in line 2, column 3");
}

#[test]
fn deep_values() {
    let mut types = Types::new();
    // Each has an object and a list.
    let text = |depth: usize| "{\"kids\":[".repeat(depth) + "{\"kids\":[]}" + &"]}".repeat(depth);
    let deep = types.read("Tree", &text(499));
    assert_eq!(deep.as_case(), 0);
    assert_eq!(types.write("Tree", &deep.as_payload()[0], false), text(499));
    let (path, message) = types.error("Tree", &text(500));
    assert_eq!(
        (path.as_str(), message.as_str()),
        ("", "lists and objects are nested too deep")
    );

    let deeper = Value::structure([vec![deep.as_payload()[0].clone()].into()]);
    let ty = types.ty("Tree");
    let trap = types
        .cx(|cx| encode(cx, ty, &deeper, false, JsonNames::Same))
        .unwrap_err();
    assert_eq!(trap.code(), Code::TooDeep);
}

#[test]
fn functions_know_their_types() {
    let text = call("json.encode", "[i,B>s", &mut [ints(&[1, 2]), false.into()]);
    assert_eq!(text, Ok("[1,2]".into()));
}
