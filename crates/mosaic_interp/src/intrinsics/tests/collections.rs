use super::*;

#[test]
fn lists_change_in_place() {
    let mut args = [ints(&[1, 2, 3]), Value::Int(9), Value::Int(3)];
    assert_eq!(call("list.insert", "![i,i,i>v", &mut args), Ok(Value::Void));
    assert_eq!(args[0], ints(&[1, 2, 3, 9]));
    let mut args = [ints(&[1, 2, 3]), Value::Int(9), Value::Int(0)];
    call("list.insert", "![i,i,i>v", &mut args).unwrap();
    assert_eq!(args[0], ints(&[9, 1, 2, 3]));
    let mut args = [ints(&[1, 2, 3]), Value::Int(1)];
    assert_eq!(call("list.remove", "![i,i>i", &mut args), Ok(Value::Int(2)));
    assert_eq!(args[0], ints(&[1, 3]));
    let mut args = [Value::list(vec![]), Value::str("a")];
    call("list.push", "![s,s>v", &mut args).unwrap();
    assert_eq!(args[0], strs(&["a"]));
}

#[test]
fn other_owners_keep_their_list() {
    let shared = ints(&[1, 2]);
    let mut args = [shared.clone(), Value::Int(3)];
    call("list.push", "![i,i>v", &mut args).unwrap();
    assert_eq!((shared, args[0].clone()), (ints(&[1, 2]), ints(&[1, 2, 3])));
}

#[test]
fn positions_outside_of_a_list() {
    for (at, count) in [(-1, 3), (4, 3), (i64::from(i32::MIN), 0)] {
        let list = ints(&vec![0; count]);
        assert_eq!(
            stop(call(
                "list.insert",
                "![i,i,i>v",
                &mut [list.clone(), Value::Int(1), Value::Int(at)]
            )),
            Code::ListIndex
        );
        assert_eq!(
            stop(call(
                "list.remove",
                "![i,i>i",
                &mut [list.clone(), Value::Int(at)]
            )),
            Code::ListIndex
        );
        assert_eq!(
            stop(call(
                "list.at",
                "[i,i>i",
                &mut [list.clone(), Value::Int(at)]
            )),
            Code::ListIndex
        );
        assert_eq!(
            call("list.get", "[i,i>?i", &mut [list, Value::Int(at)]),
            Ok(Value::None)
        );
    }
    assert_eq!(
        stop(call(
            "list.remove",
            "![i,i>i",
            &mut [ints(&[1]), Value::Int(1)]
        )),
        Code::ListIndex
    );
}

#[test]
fn lists_that_are_too_long() {
    let most = Value::Int(i32::MAX.into());
    let filled = call("list.filled", "i,s>[s", &mut [most.clone(), Value::str("")]);
    assert!(matches!(
        stop(filled),
        Code::OutOfMemory | Code::ListTooLong
    ));
    // Each copy has a third more characters than there can be.
    let long = Value::str(&"a".repeat(1 << 16));
    let replaced = call(
        "string.replace",
        "s,s,s>s",
        &mut [long.clone(), Value::str("a"), long.clone()],
    );
    assert!(matches!(
        stop(replaced),
        Code::OutOfMemory | Code::ListTooLong
    ));
    let parts = Value::list(vec![long.clone(); 1 << 16]);
    let joined = call("list.join", "[s,s>s", &mut [parts, Value::str("")]);
    assert!(matches!(
        stop(joined),
        Code::OutOfMemory | Code::ListTooLong
    ));
}

#[test]
fn a_negative_count_gives_no_items() {
    assert_eq!(
        call(
            "list.filled",
            "i,s>[s",
            &mut [Value::Int(-3), Value::str("a")]
        ),
        Ok(strs(&[]))
    );
}

#[test]
fn lists_of_bytes_stay_small() {
    let filled = call("list.filled", "i,b>[b", &mut [Value::Int(3), Value::Int(7)]).unwrap();
    assert_eq!(filled.as_list().as_bytes(), Some(&[7, 7, 7][..]));
    let bytes = call("string.to_bytes", "s>[b", &mut [Value::str("aé")]).unwrap();
    assert_eq!(bytes.as_list().as_bytes(), Some("aé".as_bytes()));
}

#[test]
fn maps_and_sets() {
    let mut map = Map::default();
    map.insert(Value::str("a"), Value::None);
    map.insert(Value::str("b"), Value::Int(1));
    let mut args = [map.into(), Value::str("a")];
    // The value was `none`, which isn't the same as no value.
    assert_eq!(
        call("map.remove", "!<s?i,s>??i", &mut args),
        Ok(Value::some(Value::None))
    );
    assert_eq!(
        call("map.remove", "!<s?i,s>??i", &mut args),
        Ok(Value::None)
    );
    assert_eq!(args[0].as_map().len(), 1);

    let mut args = [Value::from(Set::default()), Value::Float(f64::NAN)];
    assert_eq!(call("set.insert", "!{f,f>B", &mut args), Ok(true.into()));
    args[1] = f64::NAN.into();
    assert_eq!(call("set.insert", "!{f,f>B", &mut args), Ok(false.into()));
    args[1] = f64::NAN.into();
    assert_eq!(call("set.remove", "!{f,f>B", &mut args), Ok(true.into()));
    args[1] = f64::NAN.into();
    assert_eq!(call("set.remove", "!{f,f>B", &mut args), Ok(false.into()));
}

#[test]
fn text_that_people_see_as_one_character() {
    for (text, clusters) in [
        ("", &[][..]),
        ("ab", &["a", "b"]),
        ("e\u{301}\u{302}x", &["e\u{301}\u{302}", "x"]),
        ("\r\n\n", &["\r\n", "\n"]),
        ("🇩🇪🇫🇷🇺", &["🇩🇪", "🇫🇷", "🇺"]),
        ("👩‍👩‍👧👍🏽!", &["👩‍👩‍👧", "👍🏽", "!"]),
        ("한국어", &["한", "국", "어"]),
        ("क्षि", &["क्षि"]),
    ] {
        assert_eq!(
            call("string.graphemes", "s>[s", &mut [Value::str(text)]),
            Ok(strs(clusters)),
            "{text:?}"
        );
    }
}

#[test]
fn text_of_bytes() {
    let decode = |bytes: &[u8]| {
        call(
            "string.from_bytes",
            "[b>?s",
            &mut [Value::bytes(bytes.to_vec())],
        )
    };
    assert_eq!(decode("aé😀".as_bytes()), Ok(Value::str("aé😀")));
    assert_eq!(decode(b""), Ok(Value::str("")));
    for wrong in [
        &[0xff][..],
        &[0xc3],
        &[0xed, 0xa0, 0x80],
        &[0xc0, 0x80],
        &[0xf4, 0x90, 0x80, 0x80],
    ] {
        assert_eq!(decode(wrong), Ok(Value::None), "{wrong:?}");
    }
}

#[test]
fn letters_outside_of_ascii() {
    for (name, text, changed) in [
        ("string.upper", "straße", "STRASSE"),
        ("string.lower", "ÀΣ", "àς"),
        ("string.lower", "abc", "abc"),
        ("string.upper", "ABC1", "ABC1"),
    ] {
        assert_eq!(
            call(name, "s>s", &mut [Value::str(text)]),
            Ok(Value::str(changed))
        );
    }
}

#[test]
fn numbers_that_dont_fit() {
    for name in ["float.round", "float.floor", "float.ceil", "float.truncate"] {
        for value in [f64::NAN, f64::INFINITY, 2_147_483_648.0, -2_147_483_649.0] {
            assert_eq!(
                stop(call(name, "f>i", &mut [value.into()])),
                Code::FloatToInt,
                "{name} {value}"
            );
        }
    }
    for digits in [-1, 101] {
        assert_eq!(
            stop(call(
                "float.fixed",
                "f,i>s",
                &mut [1.0.into(), Value::Int(digits)]
            )),
            Code::FloatDigits
        );
    }
}
