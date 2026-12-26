use jackstay_toml::{MAX_DEPTH, Table, Value, parse};
use proptest::prelude::*;

mod support;

/// Checks `text` against `toml` too, and gives what ours makes of it.
fn read(text: &str) -> Result<Table, String> {
    if let Err(e) = support::check(text) {
        panic!("{text:?}: {e}");
    }
    parse(text).map_err(|e| e.to_string())
}

/// The value of `x` in a text that sets it to `value`.
fn x(value: &str) -> Result<Value, String> {
    let table = read(&format!("x = {value}\n"))?;
    let found = table.iter().find(|(k, _)| *k == "x").map(|(_, v)| v.clone());
    found.ok_or_else(|| "no x".to_owned())
}

#[test]
fn whole_numbers_in_every_spelling() {
    for (text, n) in [
        ("0", 0),
        ("+0", 0),
        ("-0", 0),
        ("100", 100),
        ("+7", 7),
        ("-7", -7),
        ("1_000_000", 1_000_000),
        ("0x1F", 31),
        ("0xdead_beef", 0xdead_beef),
        ("0x00ff", 255),
        ("0o755", 0o755),
        ("0b1010_0001", 0b1010_0001),
        ("9223372036854775807", i64::MAX),
        ("-9223372036854775808", i64::MIN),
    ] {
        assert_eq!(x(text), Ok(Value::Integer(n)), "{text}");
    }
    for text in [
        "01",
        "-01",
        "1_",
        "_1",
        "1__0",
        "0x",
        "0x_1",
        "0x1_",
        "+0x1",
        "-0b1",
        "0X1",
        "0b2",
        "0o8",
        "0xg",
        "+",
        "-",
        "++1",
        "9223372036854775808",
        "-9223372036854775809",
        "1 2",
        "1a",
        "",
    ] {
        assert!(x(text).is_err(), "{text}");
    }
}

#[test]
fn booleans() {
    assert_eq!(x("true"), Ok(Value::Boolean(true)));
    assert_eq!(x("false"), Ok(Value::Boolean(false)));
    for text in ["True", "yes", "on", "truefalse", "true false", "+true"] {
        assert!(x(text).is_err(), "{text}");
    }
}

#[test]
fn strings_in_every_spelling() {
    for (text, s) in [
        (r#""""#, ""),
        ("''", ""),
        (r#""a # b = [c]""#, "a # b = [c]"),
        (r#""\b\t\n\f\r\e\"\\""#, "\u{8}\t\n\u{c}\r\u{1b}\"\\"),
        (r#""\x41\u00e9\U0001F600""#, "Aé😀"),
        ("\"tab\there\"", "tab\there"),
        (r"'C:\new\x'", r"C:\new\x"),
        ("\"\u{85}\"", "\u{85}"),
        ("\"\"\"\na\nb\"\"\"", "a\nb"),
        ("\"\"\"\r\na\r\nb\"\"\"", "a\r\nb"),
        ("\"\"\"a \\  \n\n \t b\\\n\"\"\"", "a b"),
        ("\"\"\"a\\\r\n  b\"\"\"", "ab"),
        (r#""""""""#, ""),
        (r#""""a""b""""""#, "a\"\"b\"\""),
        (r#""""a\"""b""""#, "a\"\"\"b"),
        ("'''\na\\\n'b''c'''''", "a\\\n'b''c''"),
    ] {
        assert_eq!(x(text), Ok(Value::String(s.to_owned())), "{text}");
    }
    for text in [
        "\"",
        "'",
        "\"a\nb\"",
        "'a\nb'",
        "\"a\u{7}\"",
        "'a\u{7f}'",
        "\"a\rb\"",
        r#""\q""#,
        r#""\x4""#,
        r#""\u12""#,
        r#""\uD800""#,
        r#""\U00110000""#,
        "\"\\",
        "\"\"\"a",
        "'''a''",
        "\"\"\"a\rb\"\"\"",
        "\"\"\"a \\ b\"\"\"",
        "\"\"\"\"\"\"\"\"\"",
        "\"a\" \"b\"",
        "\"a\"b",
        "bare",
    ] {
        assert!(x(text).is_err(), "{text:?}");
    }
}

#[test]
fn keys_and_tables() {
    for text in [
        "",
        "\u{feff}a = 1",
        "a=1",
        " \t a\t=\t1 # why\r\n\r\n# é\n",
        "\"a b\" = 1\n'c.d' = 2\n\"\" = 3\n1-2_z = 4",
        "a.b.c = 1\na . \"b\" . d = 2",
        "[a]\nb = 1\n[c.d]\n[c]\ne = 1\n[ a . f ]",
        "[a.b.c]\n[a]\nb.d = 1",
        "a.b = 1\n[a.c]\nd = 1",
        "a = {}\nb = { c = 1, d.e = 'x', d.f = {g = true} }",
        "a = { # why\n b = 1 , \r\n\n c = 2, # last\n}",
        "a = { b # why\n = \n 1 }",
    ] {
        assert!(read(text).is_ok(), "{text:?}: {:?}", read(text));
    }
    for text in [
        "a",
        "a =",
        "a = \n1",
        "a\n= 1",
        "= 1",
        ".a = 1",
        "a. = 1",
        "a..b = 1",
        "é = 1",
        "\"\"\"a\"\"\" = 1",
        "a = 1 b = 2",
        "a = 1\na = 2",
        "a = 1\n\"a\" = 2",
        "a = 1\na.b = 2",
        "a = 1\n[a]",
        "a = 1\n[a.b]",
        "[a]\n[a]",
        "[a]\nb.c = 1\n[a.b]",
        "[a.b]\n[a]\nb.c = 1\n[a.b]",
        "[a.b]\nc = 1\n[a]\nb.c = 1",
        "a.b = 1\n[a]",
        "a = {}\na.b = 1",
        "a = {}\n[a.b]",
        "a = {}\n[a]",
        "a = {b.c = 1, b = 2}",
        "a = {b = {}, b.c = 1}",
        "a = {,}",
        "a = {b\n.c = 1}",
        "a = {b.\nc = 1}",
        "a = {b = 1,,}",
        "a = {b = 1 c = 2}",
        "a = {b = 1",
        "[a",
        "[]",
        "[a] b = 1",
        "[a]]",
        "[\na]",
        "a = 1\rb = 2",
        "a = 1 # \u{1}",
        "\u{b}a = 1",
        "a = 1\n\u{feff}b = 2",
    ] {
        assert!(read(text).is_err(), "{text:?}");
    }
}

#[test]
fn keys_come_in_order_of_their_names() {
    let Ok(table) = read("b = 1\na = 2\nc.z = 1\nc.y = 2\n") else { panic!("refused") };
    assert_eq!(table.iter().map(|(k, _)| k).collect::<Vec<_>>(), ["a", "b", "c"]);
}

#[test]
fn errors_say_where_and_what_and_what_no_setting_takes() {
    for (text, says) in [
        ("[history", "line 1, column 9: expected ] after the table's name"),
        ("\u{feff}é", "line 1, column 1: expected a key"),
        ("[a]\r\n'é' x", "line 2, column 5: expected = after the key"),
        ("a = yes", "line 1, column 5: not a value (text goes in quotes)"),
        ("a = # x", "line 1, column 5: expected a value"),
        ("a = 1\n\n a = 2", "line 3, column 2: this table or key is there already"),
        ("a = \"é", "line 1, column 7: the string is not closed"),
        (
            "a = '\u{1}'",
            "line 1, column 6: a control character, which a string holds only as an escape",
        ),
        ("a = \"b\\c\"", "line 1, column 7: not an escape TOML has (a backslash is written \\\\)"),
        ("a = 1\na.b.c = 2", "line 2, column 1: this key has a value already"),
        ("a = 1 2", "line 1, column 7: expected the end of the line"),
        ("a = {b = 1", "line 1, column 11: expected , or } after the value"),
    ] {
        assert_eq!(read(text), Err(says.to_owned()), "{text:?}");
        assert_eq!(parse(text).map_err(|e| e.unsupported), Err(false), "{text:?}");
    }
    let form = "not a whole number (no leading 0, _ only between digits, at most \
                9223372036854775807)";
    for value in ["01", "-01", "1_", "1__0", "9223372036854775808"] {
        let text = format!("a = {value}");
        assert_eq!(read(&text), Err(format!("line 1, column 5: {form}")), "{value}");
        assert_eq!(parse(&text).map_err(|e| e.unsupported), Err(false), "{value}");
    }
    let number = "not a whole number (no setting takes a decimal, a date or a time)";
    for (value, why) in [
        ("[1, 2]", "an array, which no setting takes"),
        ("1.5", number),
        ("-1e3", number),
        ("inf", number),
        ("-nan", number),
        ("1979-05-27", number),
        ("1979-05-27T07:32:00Z", number),
        ("1979-05-27 07:32:00", number),
        ("07:32:00", number),
    ] {
        let text = format!("[a]\nb = {value}");
        assert_eq!(read(&text), Err(format!("line 2, column 5: {why}")), "{value}");
        assert_eq!(parse(&text).map_err(|e| e.unsupported), Err(true), "{value}");
    }
    assert_eq!(
        read("a = 1\n[[b]]"),
        Err("line 2, column 1: an array of tables, which no setting takes".to_owned())
    );
}

#[test]
fn nesting_stops_at_the_limit() {
    let dotted = |n: usize| vec!["a"; n].join(".");
    let braces = |n: usize| format!("{}1{}", "a = {".repeat(n - 1) + "a = ", "}".repeat(n - 1));
    for nest in [
        &(|n| format!("{} = 1", dotted(n))) as &dyn Fn(usize) -> String,
        &|n| format!("[{}]", dotted(n)),
        &|n| format!("[{}]\n{} = 1", dotted(n - 5), dotted(5)),
        &|n| format!("[{}]\n{}", dotted(n - 5), braces(5)),
        &braces,
    ] {
        assert!(read(&nest(MAX_DEPTH)).is_ok(), "{:?}", read(&nest(MAX_DEPTH)));
        let e = parse(&nest(MAX_DEPTH + 1)).map_err(|e| (e.reason, e.unsupported));
        assert_eq!(e, Err(("tables nested too deep", true)));
    }
    // Far past it, refused without recursing.
    assert!(parse(&braces(1_000_000)).is_err());
    assert!(parse(&dotted(1_000_000)).is_err());
}

/// Pieces of TOML, whole and broken, to be strung together.
fn piece() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::sample::select(vec![
            "a",
            "b",
            "a.b",
            "\"a\"",
            "'b'",
            "[a]",
            "[a.b]",
            "[b.a]",
            "[",
            "]",
            "{",
            "}",
            "=",
            " = ",
            ",",
            ".",
            " ",
            "\t",
            "\n",
            "\n",
            "\r\n",
            "\r",
            "#",
            "\"",
            "'",
            "\"\"\"",
            "'''",
            "\\",
            "\\\n",
            "\\n",
            "\\u0041",
            "\\x7f",
            "1",
            "-1",
            "0x1f",
            "0b1",
            "1_0",
            "_",
            "true",
            "false",
            "1.5",
            "inf",
            "1979-05-27",
            "a = 1\n",
            "b.a = 'x'\n",
            "a.b = {b = 2}\n",
            "\u{feff}",
            "é",
            "\u{0}",
        ])
        .prop_map(str::to_owned),
        any::<char>().prop_map(String::from),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn any_text_reads_as_toml_reads_it(text in any::<String>()) {
        prop_assert!(support::check(&text).is_ok(), "{:?}", support::check(&text));
    }

    #[test]
    fn strung_together_pieces_read_as_toml_reads_them(
        pieces in prop::collection::vec(piece(), 0..24)
    ) {
        let text = pieces.concat();
        prop_assert!(support::check(&text).is_ok(), "{:?}", support::check(&text));
    }

    #[test]
    fn lines_of_settings_read_as_toml_reads_them(
        lines in prop::collection::vec(
            prop::sample::select(vec![
                "[a]", "[b]", "[a.b]", "[a.b.c]", "[c.a]", "a = 1", "b = {}", "a.b = 1", "a.c = 2",
                "b.a.c = 3", "c = {a.b = 1, a.c = 2}", "c.a = {b = 1}", "\"c\" = ''", "c.b = {a = {}}",
            ]),
            0..10,
        )
    ) {
        let text = lines.join("\n");
        prop_assert!(support::check(&text).is_ok(), "{:?}", support::check(&text));
    }

    #[test]
    fn any_quoted_text_reads_back(s in any::<String>()) {
        let quoted = s.chars().fold(String::new(), |q, c| q + &format!("\\U{:08x}", u32::from(c)));
        prop_assert_eq!(x(&format!("\"{quoted}\"")), Ok(Value::String(s)));
    }

    #[test]
    fn any_number_reads_back(n in any::<i64>()) {
        prop_assert_eq!(x(&n.to_string()), Ok(Value::Integer(n)));
        if n >= 0 {
            for text in [format!("{n:#x}"), format!("{n:#o}"), format!("{n:#b}")] {
                prop_assert_eq!(x(&text), Ok(Value::Integer(n)));
            }
        }
    }
}

/// `a.b` is on the way to `[a.b.c]`, then a dotted key adds to it: no header may name it any more.
#[test]
fn a_dotted_key_closes_a_table_that_was_on_the_way() {
    let text = "[a.b.c]\n[a]\nb.x = 1\n";
    assert_eq!(support::check(text), Ok(true));
    let named = format!("{text}[a.b]\ny = 2\n");
    assert_eq!(support::check(&named), Ok(false));
}

#[test]
fn a_value_is_only_what_it_is() {
    let table = parse("b = false\ni = 7\ns = 'x'\nt = {}\n").unwrap_or_else(|e| panic!("{e}"));
    let is: Vec<_> = table
        .iter()
        .map(|(k, v)| (k, v.as_bool(), v.as_integer(), v.as_str(), v.as_table().is_some()))
        .collect();
    let want = [
        ("b", Some(false), None, None, false),
        ("i", None, Some(7), None, false),
        ("s", None, None, Some("x"), false),
        ("t", None, None, None, true),
    ];
    assert_eq!(is, want);
}
