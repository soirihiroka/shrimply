use ebi_core::{Fraction, ListLength, Number, Type, Unit, Value};
use ebi_lang::{
    Limits,
    expression::{Bindings, CheckedExpression, Interface},
};

const NUMBER: Type = Type::Numeric(Unit::Number);

fn check(source: &str, result: Type) -> CheckedExpression {
    CheckedExpression::check("test", source, Interface::new(result), Limits::default())
        .unwrap_or_else(|error| panic!("{error}"))
}

fn run(source: &str, result: Type) -> Value {
    check(source, result)
        .evaluate(Bindings::new(), &|name, _| {
            panic!("unexpected host call {name}")
        })
        .unwrap()
}

fn scalar(value: i64) -> Value {
    Value::Number(Number::scalar(value))
}

#[test]
fn newlines_follow_the_grammar_and_semicolons_force_boundaries() {
    let source = concat!(
        "fn twice(x: Number): Number { return x * 2 }\r\n",
        "let values = [8, 9]\r\n",
        "let n:\r\nNumber = twice\r\n",
        "    (values\r\n",
        "      [0]) # the next line continues the expression\r\n",
        "      +\r\n",
        "        2\r\n",
        "let rec = {a = n}\r\n",
        "let a = rec\r\n",
        "    .a;\r\n",
        "  (+a)\r\n",
    );
    assert_eq!(run(source, NUMBER), scalar(18));

    let formatted = ebi_lang::formatter::format_source(
        "test",
        source,
        Default::default(),
        Limits::default().max_parse_steps,
    )
    .unwrap();
    assert_eq!(run(&formatted, NUMBER), scalar(18));
    assert!(formatted.contains(".a;"));
}

#[test]
fn return_newline_does_not_take_a_parenthesized_operand() {
    let error = CheckedExpression::check(
        "test",
        "return\n(1)",
        Interface::new(NUMBER),
        Limits::default(),
    )
    .err()
    .unwrap();
    assert_eq!(error.span.line, 1);
    assert!(error.message.contains("Unit"), "{error}");

    let source = "let f = fn (): Unit { return # no value\n }; f(); 4";
    assert_eq!(run(source, NUMBER), scalar(4));
}

#[test]
fn optional_parentheses_and_else_if_work_with_quoted_punctuation() {
    let source = r#"
let text = "semicolon;\""
let message = { "key:;": text }
if false {
    return "first"
} else if (len(keys(message)) == 1) {
    return "{3:02d}: {text}"
} else {
    return "last"
}"#;
    assert_eq!(
        run(source, Type::String),
        Value::String("03: semicolon;\"".into())
    );
}

#[test]
fn vectors_use_checked_cardinality_and_pointwise_arithmetic() {
    let vector = Type::List(Box::new(NUMBER), ListLength::Exact(2));
    let result = run(
        "let p = [10, 20]\nlerp(p + [2, 0], [14, 24], 0.5)",
        vector.clone(),
    );
    assert_eq!(
        result.list().unwrap().iter().cloned().collect::<Vec<_>>(),
        [scalar(13), scalar(22)]
    );
    let error = CheckedExpression::check(
        "test",
        "[1, 2, 3]",
        Interface::new(vector),
        Limits::default(),
    )
    .err()
    .unwrap();
    assert!(error.message.contains("List<Number,2>"), "{error}");
}

#[test]
fn scene_and_resource_apis_are_rejected_in_every_checked_context() {
    for source in [
        "import \"./scene\" as scene\n0",
        "let scene = <Box/>\n0",
        "fn helper(): Animation { return wait(1s) }; 0",
        "let f = fn (): Number { let data = read<Number>(\"x.json\"); return data }; 0",
        "let configured = reflect(1)\n0",
        "sig phase = 0\n0",
    ] {
        let error =
            CheckedExpression::check("test", source, Interface::new(NUMBER), Limits::default())
                .err()
                .unwrap_or_else(|| panic!("checked restricted source: {source}"));
        assert_eq!(error.code, "S141", "{error}");
    }
}

#[test]
fn host_values_and_local_mutation_are_fresh_and_work_is_bounded() {
    let program = CheckedExpression::check(
        "test",
        "mut total = sample\nrepeat 2 { total = total + current() }\ntotal",
        Interface::new(NUMBER)
            .input("sample", NUMBER)
            .input("unused", Type::String)
            .function("current", NUMBER, []),
        Limits {
            max_operations: 100,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(program.inputs().collect::<Vec<_>>(), ["sample"]);
    for (input, sample, expected) in [(2, 4, 10), (5, 2, 9)] {
        let result = program
            .evaluate(
                Bindings::from(vec![("sample".to_owned(), scalar(input))]),
                &|name, _| {
                    assert_eq!(name, "current");
                    Ok(scalar(sample))
                },
            )
            .unwrap();
        assert_eq!(result, scalar(expected));
    }
    let invalid = program
        .evaluate(
            Bindings::from(vec![("sample".to_owned(), scalar(1))]),
            &|_, _| {
                Ok(Value::Number(Number {
                    value: Fraction::NaN,
                    unit: Unit::Number,
                }))
            },
        )
        .unwrap_err();
    assert!(invalid.message.contains("finite"), "{invalid}");
    let bounded = CheckedExpression::check(
        "test",
        "mut a = 1\nrepeat 1000 { a = a + 1 }\na",
        Interface::new(NUMBER),
        Limits {
            max_operations: 40,
            ..Limits::default()
        },
    )
    .unwrap();
    let error = bounded
        .evaluate(Bindings::new(), &|_, _| unreachable!())
        .unwrap_err();
    assert_eq!(error.code, "S303");
}

#[test]
fn temporary_collections_are_subject_to_value_limits() {
    let limits = Limits {
        data: ebi_data::Limits {
            max_values: 1,
            ..Default::default()
        },
        ..Default::default()
    };
    let expression =
        CheckedExpression::check("test", "len([1, 2])", Interface::new(NUMBER), limits).unwrap();
    let error = expression
        .evaluate(Bindings::new(), &|_, _| unreachable!())
        .unwrap_err();
    assert_eq!(error.code, "S303");
}

#[test]
fn fractional_frame_rates_stay_exact_through_drop_frame_boundaries() {
    let rate = Fraction::new(30_000_u64, 1_001_u64);
    let program = CheckedExpression::check(
        "test",
        "timecode(frame_index(time, fps), fps, true)",
        Interface::new(Type::String)
            .input("time", Type::Numeric(Unit::Duration))
            .input("fps", Type::Numeric(Unit::Rate)),
        Limits::default(),
    )
    .unwrap();
    for (rate, frame, output) in [
        (rate, 1799, "00:00:59;29"),
        (rate, 1800, "00:01:00;02"),
        (rate * Fraction::from(2), 3600, "00:01:00;04"),
    ] {
        let inputs = Bindings::from(vec![
            (
                "time".to_owned(),
                Value::Number(Number {
                    value: Fraction::from(frame) / rate,
                    unit: Unit::Duration,
                }),
            ),
            (
                "fps".to_owned(),
                Value::Number(Number {
                    value: rate,
                    unit: Unit::Rate,
                }),
            ),
        ]);
        assert_eq!(
            program.evaluate(inputs, &|_, _| unreachable!()).unwrap(),
            Value::String(output.into())
        );
    }
}

#[test]
fn long_else_if_chains_hit_the_parser_nesting_limit() {
    let source = format!(
        "if false {{ return 0 }}{} else {{ return 1 }}",
        " else if false { return 0 }".repeat(1000)
    );
    let error =
        ebi_lang::parser::parse("nested", &source, Limits::default().max_parse_steps).unwrap_err();
    assert!(error.message.contains("nesting"), "{error}");
}

#[test]
fn markup_on_its_own_line_starts_a_scene_statement() {
    let source = "let scale = 1\n<Animation>{wait(scale * 1s)}</Animation>\nwait(0.5s)";
    let mut sources = ebi_lang::MemorySources::default();
    sources.insert("scene.ebi", source);
    let animation = ebi_lang::Engine::default()
        .prepare("scene.ebi", &sources, &std::collections::BTreeMap::new())
        .unwrap();
    assert_eq!(animation.animation.duration, Fraction::new(3_u64, 2_u64));
}

#[test]
fn an_incomplete_tag_after_an_expression_is_available_to_editor_recovery() {
    let source = "let size = 10pt\n<Bo";
    let recovery =
        ebi_lang::parser::parse_recovering("scene", source, Limits::default().max_parse_steps);
    assert_eq!(recovery.module.statements.len(), 1);
    assert_eq!(
        recovery.markup.last().map(|opening| opening.name.as_str()),
        Some("Bo")
    );
}

#[test]
fn property_expressions_use_seconds_implicitly() {
    let duration = Type::Numeric(Unit::Duration);
    let time = Value::Number(Number::parse("750ms").unwrap());
    let input = || Bindings::from(vec![("time".to_owned(), time.clone())]);
    for (source, expected) in [
        ("time * 40", scalar(30)),
        ("time * 4 + 2", scalar(5)),
        ("3 / time", scalar(4)),
        ("if time < 1 { return 1 }\n0", scalar(1)),
        ("if time == 0.75 { return 1 }\n0", scalar(1)),
        ("6 / time", scalar(8)),
        ("shake(time * 8)", scalar(6)),
        ("time + 0.25", scalar(1)),
        ("1 - time", Value::Number(Number::parse("0.25").unwrap())),
    ] {
        let interface = Interface::new(NUMBER)
            .input("time", duration.clone())
            .function(
                "shake",
                NUMBER,
                [ebi_lang::prelude::Parameter {
                    name: "phase",
                    ty: NUMBER,
                    required: true,
                }],
            );
        let program = CheckedExpression::check("test", source, interface, Limits::default())
            .unwrap_or_else(|error| panic!("{source}: {error}"));
        assert_eq!(
            program
                .evaluate(input(), &|_, args| Ok(args["phase"].clone()))
                .unwrap(),
            expected,
            "{source}",
        );
    }
    let program = CheckedExpression::check(
        "test",
        "[shake(time), shake(time * 2)]",
        Interface::new(Type::List(Box::new(NUMBER), ListLength::Exact(2)))
            .input("time", duration)
            .function(
                "shake",
                NUMBER,
                [ebi_lang::prelude::Parameter {
                    name: "phase",
                    ty: NUMBER,
                    required: true,
                }],
            ),
        Limits::default(),
    )
    .unwrap();
    let result = program
        .evaluate(input(), &|_, args| Ok(args["phase"].clone()))
        .unwrap();
    let values = result.list().unwrap();
    assert_eq!(values[0], Value::Number(Number::parse("0.75").unwrap()));
    assert_eq!(values[1], Value::Number(Number::parse("1.5").unwrap()));
}

#[test]
fn string_match_selects_one_case_and_requires_exhaustiveness() {
    let source = r#"
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
"#;
    let interface = Interface::new(NUMBER).function("mouth", Type::String, []);
    let program =
        CheckedExpression::check("test", source, interface.clone(), Limits::default()).unwrap();
    for (shape, expected) in [("A", 0), ("B", 1), ("X", 2)] {
        let calls = std::cell::Cell::new(0);
        let result = program
            .evaluate(Bindings::new(), &|name, _| {
                assert_eq!(name, "mouth");
                calls.set(calls.get() + 1);
                Ok(Value::String(shape.into()))
            })
            .unwrap();
        assert_eq!(result, scalar(expected));
        assert_eq!(calls.get(), 1);
    }
    assert_eq!(
        run(
            r#"
fn exact(shape: "A"): Number { return 1 }
fn classify(shape: "A" | "B"): Number {
    match shape {
        case "A" { return exact(shape) }
        case "B" { return 2 }
    }
}
classify("A")
"#,
            NUMBER
        ),
        scalar(1)
    );
    for (source, expected) in [
        (
            r#"match mouth() { case "A" { return 0 } }"#,
            "non-exhaustive",
        ),
        (
            r#"match mouth() { case _ { return 0 } case "A" { return 1 } }"#,
            "unreachable",
        ),
        (
            r#"match mouth() { case "A" { return 0 } case "A" { return 1 } case _ { return 2 } }"#,
            "duplicate",
        ),
    ] {
        let error = CheckedExpression::check("test", source, interface.clone(), Limits::default())
            .err()
            .unwrap();
        assert!(error.message.contains(expected), "{error}");
    }
}

#[test]
fn ternary_expressions_group_like_other_operators_and_evaluate_lazily() {
    let source = "t < 1 ? 0 : 100";
    let program = CheckedExpression::check(
        "test",
        source,
        Interface::new(NUMBER).input("t", Type::Numeric(Unit::Duration)),
        Limits::default(),
    )
    .unwrap();
    for (time, expected) in [("999ms", 0), ("1s", 100)] {
        let t = Value::Number(Number::parse(time).unwrap());
        let inputs = Bindings::from(vec![("t".to_owned(), t)]);
        assert_eq!(
            program.evaluate(inputs, &|_, _| unreachable!()).unwrap(),
            scalar(expected)
        );
    }
    assert_eq!(run("true or false ? 1 + 2 : 1 / 0", NUMBER), scalar(3));
    assert_eq!(run("false ? 0 : true ? 7 : 1 / 0", NUMBER), scalar(7));
    assert_eq!(run("true ? false ? 1 / 0 : 3 : 1 / 0", NUMBER), scalar(3));
    assert_eq!(
        run(r#""{true ? 12 : 0:04d}""#, Type::String),
        Value::String("0012".into())
    );
    for source in ["1 ? 2 : 3", "true ? 1", "true ? 1 :"] {
        assert!(
            CheckedExpression::check("test", source, Interface::new(NUMBER), Limits::default())
                .is_err(),
            "{source}"
        );
    }

    let formatted = ebi_lang::formatter::format_source(
        "test",
        "t<1?0:100",
        Default::default(),
        Limits::default().max_parse_steps,
    )
    .unwrap();
    assert_eq!(formatted.trim(), source);
}
