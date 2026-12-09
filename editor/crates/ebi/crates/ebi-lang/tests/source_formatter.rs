use ebi_lang::{
    formatter::{FormatOptions, format_source},
    parser,
};

fn format(source: &str) -> String {
    format_source("main.ebi", source, FormatOptions::default(), 1_000_000).unwrap()
}
fn normalized(source: &str) -> serde_json::Value {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(object) => {
                object.remove("span");
                object.remove("comments");
                object.remove("name_span");
                object.remove("type_span");
                if object
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|name| name.starts_with("$fn"))
                {
                    object.insert("name".into(), serde_json::Value::String("$fn".into()));
                }
                for value in object.values_mut() {
                    strip(value);
                }
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    strip(value)
                }
            }
            _ => {}
        }
    }
    let mut value =
        serde_json::to_value(parser::parse("main.ebi", source, 1_000_000).unwrap()).unwrap();
    strip(&mut value);
    value
}
fn parity(source: &str) -> String {
    let formatted = format(source);
    assert_eq!(normalized(source), normalized(&formatted), "{formatted}");
    assert_eq!(
        format(&formatted),
        formatted,
        "formatter must be idempotent"
    );
    formatted
}

#[test]
fn blocks_generics_operators_and_small_containers_have_stable_layout() {
    let source = "type Row={x:Number,y:Number}\nfn choose<T:Numeric=Number>(a:T,b:T):T{if a<b{return -a+b**2}else{return a}}\nlet rows=read<List<Row>>(\"rows.json\")\nlet d={\"key\": [1,2,3]}\nlet v=d[\"key\"]\n";
    let formatted = parity(source);
    assert!(formatted.contains("if a < b {"), "{formatted}");
    assert!(
        formatted.contains("read<List<Row>>(\"rows.json\")"),
        "{formatted}"
    );
    assert!(formatted.contains("d[\"key\"]"), "{formatted}");
    assert!(formatted.contains("-a + b ** 2"), "{formatted}");
}

#[test]
fn comments_raw_strings_and_formatted_literals_are_preserved_verbatim() {
    let source = "# leading  comment\nlet data=r\"{ \\\"key\\\": 10 }\" # trailing let fn\nlet label=\"value {round(2.5):>08.2f}; literal {{x}}\"\nlet tint=Color(\"#3584e4\")\ntype Pair={ # type comment\nx:Number, # field comment\ny:Number}\nfn show( # argument comment\na:Number):Number{ # body comment\nreturn a # result comment\n}\n";
    let formatted = parity(source);
    for text in [
        "# leading  comment",
        "# trailing let fn",
        "# type comment",
        "# field comment",
        "# argument comment",
        "# body comment",
        "# result comment",
        "r\"{ \\\"key\\\": 10 }\"",
        "\"value {round(2.5):>08.2f}; literal {{x}}\"",
        "#3584e4",
    ] {
        assert!(formatted.contains(text), "missing {text} in {formatted}");
    }
}

#[test]
fn multiline_sql_and_raw_templates_keep_their_contents_and_indentation() {
    let source = r####"let sql="""
  SELECT "value", 'quoted'
  FROM samples
  WHERE value > {2:.1f}
"""
let literal=r'''{ literal }
  # still inside string
'''
"####;
    let formatted = parity(source);
    assert!(formatted.contains("\n  SELECT \"value\", 'quoted'\n  FROM samples\n"));
    assert!(formatted.contains("r'''{ literal }\n  # still inside string\n'''"));
}

#[test]
fn generic_lookahead_rollback_and_nested_literal_expressions_do_not_duplicate_source() {
    for source in [
        "let a=1\nlet b=2\nlet yes=a<b+1\n",
        "let label=\"nested {str(1,format=\"04d\")}\"\n",
        "let yes=not(false or true)\n",
        "let empty={}\nlet items=[]\n",
        "let d={ # comment in an empty literal\n}\n",
        "let duration=4m1s+0.5s\nwait(duration)\n",
    ] {
        parity(source);
    }
}

#[test]
fn wrapping_is_only_inserted_where_the_parser_accepts_continuations() {
    let source = "let values=[123456789,234567890,345678901,456789012]\nlet point=[123456789pt, 234567890pt]\n";
    let options = FormatOptions {
        line_width: 20,
        ..Default::default()
    };
    let formatted = format_source("main.ebi", source, options, 1_000_000).unwrap();
    assert_eq!(normalized(source), normalized(&formatted));
    assert_eq!(
        format_source("main.ebi", &formatted, options, 1_000_000).unwrap(),
        formatted
    );
    assert!(formatted.contains('\n'));
}

#[test]
fn nested_groups_fit_at_their_final_indentation() {
    let source = r#"let texture=Texture(size=[72,72],pixels=[Color("blue5"),Color("orange3")])"#;
    let options = FormatOptions {
        indent_width: 2,
        line_width: 42,
        ..Default::default()
    };
    let format = |source| format_source("main.ebi", source, options, 1_000_000).unwrap();
    let formatted = format(source);
    assert_eq!(
        formatted,
        concat!(
            "let texture = Texture(\n",
            "  size = [72, 72],\n",
            "  pixels = [\n",
            "    Color(\"blue5\"),\n",
            "    Color(\"orange3\")\n",
            "  ]\n",
            ")\n",
        )
    );
    assert_eq!(normalized(source), normalized(&formatted));
    assert_eq!(format(&formatted), formatted);

    let source = concat!(
        "let pixels=Texture(size=[72,72],fill=Color(\"blue5\")).crop(min=[1,1],size=[70,70])\n",
        "let texture=Texture(size=[72,72],pixels=[Color(\"blue5\"),Color(\"orange3\")])\n",
    );
    let formatted = format_source("main.ebi", source, FormatOptions::EDITOR, 1_000_000).unwrap();
    assert!(
        formatted.contains("Texture(\n  size = [72, 72],"),
        "{formatted}"
    );
    assert!(
        formatted.contains(").crop(min = [1, 1], size = [70, 70])"),
        "{formatted}"
    );
    assert!(
        formatted.contains("  pixels = [Color(\"blue5\"), Color(\"orange3\")]"),
        "{formatted}"
    );
    assert_eq!(normalized(source), normalized(&formatted));
}

#[test]
fn method_chains_wrap_together_with_one_continuation_indent() {
    let source = concat!(
        "let texture=Texture(size=[240,160])\n",
        ".crop(min=[10,10],size=[200,100])\n",
        ".crop(min=[20,20],size=[160,80])\n",
        ".crop(min=[30,30],size=[120,40])\n",
        "let short=first().second(1).\nthird(2)\n",
    );
    let format =
        |source| format_source("main.ebi", source, FormatOptions::EDITOR, 1_000_000).unwrap();
    let formatted = format(source);
    assert_eq!(
        formatted,
        concat!(
            "let texture = Texture(size = [240, 160])\n",
            "  .crop(min = [10, 10], size = [200, 100])\n",
            "  .crop(min = [20, 20], size = [160, 80])\n",
            "  .crop(min = [30, 30], size = [120, 40])\n",
            "let short = first().second(1).third(2)\n",
        )
    );
    assert_eq!(normalized(source), normalized(&formatted));
    assert_eq!(format(&formatted), formatted);

    let source = "let result=first().property.second().third().value";
    let narrow = FormatOptions {
        line_width: 34,
        ..FormatOptions::EDITOR
    };
    let formatted = format_source("main.ebi", source, narrow, 1_000_000).unwrap();
    assert!(
        formatted.contains("\n  .property.second()\n  .third()\n  .value"),
        "{formatted}"
    );
    assert_eq!(normalized(source), normalized(&formatted));
    assert_eq!(
        format_source("main.ebi", &formatted, narrow, 1_000_000).unwrap(),
        formatted
    );
}

#[test]
fn long_parameter_lists_calls_and_tag_openings_wrap_at_item_boundaries() {
    let formatted = parity(concat!(
        "fn combine(first_value: Number, second_value: Number, third_value: Number, fourth_value: Number): Number { return first_value }\n",
        "let combined = combine(first_value=123456789, second_value=234567890, third_value=345678901, fourth_value=456789012)\n",
        "let label = <Text font_size={36pt} fill=\"blue3\" position={[12pt,24pt]} opacity={0.75} text=\"Keep  this spacing\"/>\n",
        "let box = <Box w-240 h-180 rounded-lg><Text font_size={36pt} fill=\"purple3\" position={[12pt,24pt]} opacity={0.75}>Keep  this body</Text></Box>\n",
    ));
    assert!(formatted.contains("fn combine(\n    first_value: Number,\n"));
    assert!(formatted.contains("let combined = combine(\n    first_value = 123456789,\n"));
    assert!(formatted.contains("<Text\n    font_size={36pt}\n    fill=\"blue3\"\n"));
    assert!(formatted.contains(r#"text={"Keep  this body"}"#));
}

#[test]
fn markup_delimiters_align_with_each_opener_and_preserve_literal_text() {
    let formatted = parity(concat!(
        "let box = <Box\n    w-120>\n",
        "    <Box\n        h-80\n        />\n",
        "    <Text>keep this whitespace\n      </Text>\n",
        "    </Box>\n",
    ));
    assert_eq!(
        formatted,
        concat!(
            "let box = <Box w-120>\n",
            "    <Box h-80 />\n",
            "    <Text>keep this whitespace\n      </Text>\n",
            "</Box>\n",
        ),
    );

    let nested = parity(&format!(
        "<Box children={{[<Text text=\"{}\"/>]}}/>",
        "long text ".repeat(12),
    ));
    assert!(
        nested.contains("\n    children={[\n        <Text\n            text="),
        "{nested}"
    );
    assert!(nested.contains("\n        />\n    ]}\n/>"), "{nested}");
}

#[test]
fn invalid_source_fails_before_any_replacement_can_be_published() {
    let error =
        format_source("broken.ebi", "let broken=(", Default::default(), 1_000_000).unwrap_err();
    assert_eq!(error.source, "broken.ebi");
    assert_eq!(error.code, "S002");
    assert!(
        format_source(
            "main.ebi",
            "wait(1s)",
            FormatOptions {
                indent_width: 0,
                ..Default::default()
            },
            1_000_000
        )
        .is_err()
    );
}

#[test]
fn all_guide_scenes_preserve_the_canonical_ast() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../../docs/source/ebi/scenes");
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|extension| extension.to_str()) == Some("ebi") {
            let source = std::fs::read_to_string(&path).unwrap();
            let expected = normalized(&source);
            for options in [
                FormatOptions::default(),
                FormatOptions::EDITOR,
                FormatOptions {
                    line_width: 38,
                    use_tabs: true,
                    ..FormatOptions::EDITOR
                },
            ] {
                let format =
                    |text| format_source(path.to_str().unwrap(), text, options, 1_000_000).unwrap();
                let formatted = format(&source);
                assert_eq!(
                    normalized(&formatted),
                    expected,
                    "{}\n{formatted}",
                    path.display()
                );
                assert_eq!(format(&formatted), formatted, "{}", path.display());
            }
        }
    }
}

#[test]
#[ignore = "measured by make source-format-bench"]
fn source_formatter_benchmark() {
    let mut source = String::new();
    for index in 0..2000 {
        source.push_str(&format!("let value_{index}=[12pt, -34pt]\n"));
    }
    let started = std::time::Instant::now();
    let formatted = format(&source);
    eprintln!(
        "source formatter: {} bytes, 2000 declarations, {} us",
        source.len(),
        started.elapsed().as_micros()
    );
    assert_eq!(normalized(&source), normalized(&formatted));
}

#[test]
fn named_arguments_use_equals_and_markup_text_is_preserved() {
    let formatted = parity(
        "let marker=Box(fill=Color(\"blue3\"), width=2*(12pt), height=2*(12pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)\nlet label=<Text> literal  # text {round(2.5):.1f} </Text>\n",
    );
    assert!(formatted.contains("radius = \"full\""), "{formatted}");
    assert!(formatted.contains("<Text> literal  # text {round(2.5):.1f} </Text>"));
}

#[test]
fn colon_arguments_are_rejected_while_type_and_dictionary_colons_remain_valid() {
    for source in [
        "let marker=Box(width:12pt)",
        "fn helper(value:Number):Number{return value}\nhelper(value:1)",
    ] {
        let error = format_source("main.ebi", source, Default::default(), 100_000).unwrap_err();
        assert_eq!(error.code, "S002");
        assert!(error.message.contains("named arguments use '='"), "{error}");
    }
    parity(
        "type Pair={x:Number,y:Number}\nfn identity(value:Pair):Pair{return value}\nlet data={\"x\":1}\nlet pair=identity(value={x=1,y=2})\n",
    );
}

#[test]
fn hash_comments_have_no_hex_exception_and_strings_keep_hashes() {
    let source =
        "#abcdef\n#12345678\nlet text=\"#abcdef // literal\" # cafe\nlet tint=Color(\"#3584e4\")\n";
    let formatted = parity(source);
    assert!(formatted.starts_with("#abcdef\n#12345678\n"));
    assert_eq!(
        parity("# keep trailing spaces  "),
        "# keep trailing spaces  \n"
    );
    let module = parser::parse("main.ebi", &formatted, 100_000).unwrap();
    assert_eq!(module.statements.len(), 2);
    assert!(parser::parse("main.ebi", "// comment\nwait(1s)", 100_000).is_err());
    assert!(parser::parse("main.ebi", "/* comment */\nwait(1s)", 100_000).is_err());
}

#[test]
fn all_control_flow_and_type_operations_preserve_the_canonical_ast() {
    for source in [
        "enum Choice{Empty,Value(Number)}\nfn extract(choice:Choice):Number{match choice{case Choice.Empty{return 0} case Choice.Value(value){return value}}}\n",
        "import \"shared.ebi\" as shared\nmut phase=0deg\nsig size=sin(phase)\n<Animation absolute flow=\"sequence\">{animate(phase,to=360deg,duration=1s)}</Animation>\nrepeat 3{wait(1ms)}\nAnimation(children=[wait(100ms),wait(400ms)],flow=\"sequence\").repeat(4)\nfor value in [1,2,3]{assert(value>0)}\n",
        "type XY={x:Number,y:Number}\ntype Combined=XY & {z:Number}\ntype Smaller=Combined - {x:Number}\ntype Choice={x:Number}|{y:Number}\n",
        "fn transform<T:Numeric=Number>(input:T,scale:Number=2):T{return input*scale}\nlet size=reflect(64pt,label=\"Base Size\",key=\"shapes.size\")\n",
    ] {
        parity(source);
    }
}

#[test]
fn editor_formats_long_text_and_xml_children_and_keeps_caret_positions() {
    let source = concat!(
        "let title = <Text font={Font([\"sans-serif\"])} font_size={72pt} font_weight={650} fill=\"light1\">Hello World</Text>\n",
        "<Box>\n",
        "    <Box>\n",
        "        {title}\n",
        "    </Box>\n",
        "</Box>\n",
        "wait(1s)\n",
    );
    let anchor = source.find("World").unwrap();
    let caret = source.find("wait").unwrap() + 1;
    let (formatted, offsets) =
        ebi_lang::formatter::format_editor_source(source, [anchor, caret], false).unwrap();
    assert!(
        formatted.contains(r#"  text={"Hello World"}"#),
        "{formatted}"
    );
    assert!(
        formatted.contains("<Box>\n  <Box>{title}</Box>\n</Box>"),
        "{formatted}"
    );
    assert_eq!(
        offsets,
        [
            formatted.find("World").unwrap(),
            formatted.find("wait").unwrap() + 1
        ]
    );
    assert_eq!(normalized(source), normalized(&formatted));
    assert_eq!(
        format_source("editor", &formatted, FormatOptions::EDITOR, 1_000_000).unwrap(),
        formatted
    );

    let end = source.find("\n<Box>").unwrap();
    let title = &source[..end + 1];
    let (formatted, offsets) =
        ebi_lang::formatter::format_editor_source(title, [end, title.len()], false).unwrap();
    assert_eq!(offsets, [formatted.trim_end().len(), formatted.len()]);
}
