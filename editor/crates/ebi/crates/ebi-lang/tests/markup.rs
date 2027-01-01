use ebi_core::{CornerRadius, Fraction, Geometry, Paint, Property, Value};
use ebi_lang::{Engine, MemorySources};
fn prepare(source: &str) -> Result<ebi_lang::Prepared, ebi_core::Diagnostic> {
    let mut files = MemorySources::default();
    files.insert("main.ebi", format!("{}\nAnimation()", source));
    Engine::default().prepare("main.ebi", &files, &Default::default())
}
#[test]
fn native_markup_lowers_into_the_same_typed_shapes_and_formats_text() {
    let prepared=prepare(r#"let count=7
let label=<Text fill="blue3">hello {{literal}} {count:04d} &amp; more</Text>
let card=<Box w-96 h-40 pill border-2 border-light1 fill={LinearGradient(from=Color("blue3"),to=Color("purple3"))} x_align={Align.Center} y_align={Align.Center}><Text>native</Text></Box>
Animation(children=[label])
Animation(children=[card])
wait(1s)"#).unwrap();
    let Geometry::Text { text, .. } = prepared.animation.find("label").unwrap().geometry.as_ref()
    else {
        panic!("Text alias")
    };
    assert_eq!(text.as_ref(), "hello {literal} 0007 & more");
    let card = prepared.animation.find("card").unwrap();
    let Geometry::Box { radius, children } = card.geometry.as_ref() else {
        panic!("painted container")
    };
    assert_eq!(
        (
            card.layout.width.unwrap().value,
            card.layout.height.unwrap().value
        ),
        (96.into(), 40.into())
    );
    assert_eq!(radius, &CornerRadius::Pill);
    assert_eq!(children.len(), 1);
    assert!(prepared.animation.find(&children[0].id).is_some());
    assert!(matches!(card.fill, Paint::LinearGradient { .. }));
    assert_eq!(card.stroke.as_ref().unwrap().width, 2.into());
}
#[test]
fn markup_diagnostics_explain_syntax_types_and_design_mistakes() {
    for (source, expected) in [
        ("let x=<Box><Text>bad</Box>>", "does not match"),
        ("let x=<Box width=12pt/>", "quoted string or"),
        ("let x=<Box width={\"bad\"}/>", "Length"),
        ("let x=<Box fill=\"not-a-color\"/>", "unknown color"),
        ("let x=<Box nonesuch/>", "unknown native utility"),
        ("let x=<Text card>x</Text>", "does not support"),
        ("let x=<Box from-blue3/>", "direction"),
        ("let x=<Box bg-gradient-to-r/>", "starting color"),
        ("let x=<Box via-blue3/>", "direction"),
        ("let x=<Box to-purple3/>", "direction"),
        ("let x=<Box fill=\"blue3\" fill=\"red3\"/>", "duplicate"),
    ] {
        let error = prepare(source).unwrap_err().to_string();
        assert!(error.contains(expected), "{source}: {error}");
    }
}
#[test]
fn markup_signal_arguments_retain_existing_property_animation() {
    let prepared = prepare(
        r#"mut size=30pt
mut tint=Color("blue3")
let shape=<Box width={size} height={20pt} fill={tint} pill x_align={Align.Center} y_align={Align.Center}><Text text-sm>signal</Text></Box>
Animation(children=[shape])
<Animation absolute flow="sequence">{animate(size,to=90pt,duration=1s,ease="linear")}</Animation>
animate(tint,to=Color("orange3"),duration=1s,ease="linear")
"#,
    )
    .unwrap();
    let frame = prepared
        .animation
        .sample(Fraction::new(1u64, 2u64))
        .unwrap();
    let shape = &frame[0];
    assert_eq!(
        shape.property(Property::Width).unwrap(),
        Value::Number(ebi_core::Number {
            value: 60.into(),
            unit: ebi_core::Unit::Length
        })
    );
    assert_ne!(
        shape.fill,
        Paint::Solid(ebi_core::Color::parse("blue3").unwrap())
    );
    assert!(matches!(
        shape.geometry.as_ref(),
        Geometry::Box {
            radius: CornerRadius::Pill,
            ..
        }
    ));
}
#[test]
fn gradient_values_validate_stops_and_do_not_silently_accept_invalid_data() {
    for (source, expected) in [
        (
            r#"let x=LinearGradient(stops=[{offset=0,color=Color("red")},{offset=0.5,color=Color("blue")}])"#,
            "end at offset 1",
        ),
        (
            r#"let x=LinearGradient(stops=[{offset=0,color=Color("red")},{offset=0.8,color=Color("blue")},{offset=0.7,color=Color("white")},{offset=1,color=Color("black")}])"#,
            "nondecreasing",
        ),
        (
            r#"let x=LinearGradient(from=Color("blue3"),stops=[])"#,
            "not both",
        ),
    ] {
        let error = prepare(source).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}
#[test]
fn markup_interpolation_spans_keep_distinct_cached_values_and_signal_snapshots() {
    let prepared = prepare(
        r#"mut count=1
sig description="count={count}"
count=5
let snapshot=description
let label=<Text>{snapshot} + {6:02d} = {11} / done</Text>
Animation(children=[label])
wait(1s)"#,
    )
    .unwrap();
    let Geometry::Text { text, .. } = prepared.animation.find("label").unwrap().geometry.as_ref()
    else {
        panic!("label")
    };
    assert_eq!(text.as_ref(), "count=5 + 06 = 11 / done");
    let prepared =
        prepare("let card=<Box width={64pt} height={64pt} fill=\"light1\" x_align={Align.Center} y_align={Align.Center}>first<Text>middle</Text>last</Box>\nAnimation(children=[card])\nwait(1s)")
            .unwrap();
    let children = prepared
        .animation
        .find("card")
        .unwrap()
        .geometry
        .children()
        .unwrap();
    let text = children
        .iter()
        .map(|child| {
            if let Geometry::Text { text, .. } = child.geometry.as_ref() {
                text.as_ref()
            } else {
                panic!("text")
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(text, ["first", "middle", "last"]);
}
#[test]
fn gradient_fill_to_and_transform_to_interpolate_paints() {
    let scene = prepare(
        "let shape=Box(fill=LinearGradient(angle=90deg, from=Color(\"blue3\"), to=Color(\"purple3\")), width=64pt, height=64pt, x_align=Align.Center, y_align=Align.Center)\nshape.fill_to(to=Color(\"orange3\"), duration=1s)",
    )
    .unwrap();
    let root = scene.animation.find("shape").unwrap();
    let mid = scene
        .animation
        .sample_element(root, Fraction::new(1u64, 2u64))
        .unwrap();
    assert!(matches!(mid.fill, Paint::LinearGradient { .. }));
    let end = scene
        .animation
        .sample_element(root, Fraction::from(1))
        .unwrap();
    assert_eq!(
        end.fill,
        Paint::Solid(ebi_core::Color::parse("orange3").unwrap())
    );

    let morphed = prepare(
        "let a=Box(fill=LinearGradient(angle=0deg, from=Color(\"blue3\"), to=Color(\"purple3\")), width=64pt, height=64pt, x_align=Align.Center, y_align=Align.Center)\nlet b=Box(fill=LinearGradient(angle=90deg, from=Color(\"green3\"), to=Color(\"orange3\")), width=96pt, height=48pt, x_align=Align.Center, y_align=Align.Center)\na.transform_to(to=b, duration=1s)",
    )
    .unwrap();
    let root = morphed.animation.find("a").unwrap();
    let mid = morphed
        .animation
        .sample_element(root, Fraction::new(1u64, 2u64))
        .unwrap();
    let Paint::LinearGradient { angle, stops } = mid.fill else {
        panic!("expected interpolated LinearGradient");
    };
    assert_eq!(angle, Fraction::from(45));
    assert_eq!(stops.len(), 2);
}
#[test]
fn later_corner_utilities_and_explicit_radius_have_consistent_precedence() {
    for (source, expected) in [
        (
            "let shape=<Box pill rounded-4 width={64pt} height={64pt} fill=\"light1\" x_align={Align.Center} y_align={Align.Center}/>\nAnimation(children=[shape])",
            CornerRadius::Fixed(4.into()),
        ),
        (
            "let shape=<Box rounded-4 pill width={64pt} height={64pt} fill=\"light1\" x_align={Align.Center} y_align={Align.Center}/>\nAnimation(children=[shape])",
            CornerRadius::Pill,
        ),
        (
            "let shape=<Box pill radius={3pt} width={64pt} height={64pt} fill=\"light1\" x_align={Align.Center} y_align={Align.Center}/>\nAnimation(children=[shape])",
            CornerRadius::Fixed(3.into()),
        ),
    ] {
        let prepared = prepare(source).unwrap();
        let Geometry::Box { radius, .. } =
            prepared.animation.find("shape").unwrap().geometry.as_ref()
        else {
            panic!("Box")
        };
        assert_eq!(radius, &expected);
    }
}
#[test]
fn relative_pill_radius_does_not_claim_percentages_are_point_lengths() {
    let error = prepare("let shape=<Box pill w-50% h-50% fill=\"light1\" x_align={Align.Center} y_align={Align.Center}/>\nlet invalid=shape.radius\nwait(1s)")
        .unwrap_err()
        .to_string();
    assert!(error.contains("radius depends on its parent"), "{error}");
}
#[test]
fn text_uses_the_native_registry_without_the_label_alias() {
    let prepared =
        prepare("let label=Text(\"registered\")\nAnimation(children=[label])\nwait(1s)").unwrap();
    assert!(
        matches!(prepared.animation.find("label").unwrap().geometry.as_ref(),Geometry::Text{text,..}if text.as_ref()=="registered")
    );
    let error = prepare("let Text=1").unwrap_err().to_string();
    assert!(
        error.contains("protected") || error.contains("reserved"),
        "{error}"
    );
    prepare("let Label=1\nwait(1s)").unwrap();
    for source in ["Label(\"removed\")", "<Label>removed</Label>"] {
        assert!(prepare(&format!("{source}\nwait(1s)")).is_err());
    }
}

#[test]
fn xml_calls_use_callable_parameters_and_nested_children() {
    let source = r#"
fn describe(numeric: Number, arg: "string1" | "string2", title: String, enabled: Bool = true): String {
    return "{numeric} {arg} {title} {enabled}"
}
fn identity<T>(value: T): T { return value }
fn collect<T>(children: List<T>): List<T> { return children }
fn paint(fill: Color): Color { return fill }
fn measure(width: Length): Length { return width }
fn choose(design: Number): Number { return design }
let callbacks = {describe=describe}
let enabled = <callbacks.describe numeric-1 arg-string1 title="first" enabled/>
let disabled = <describe numeric--2.5 arg-string2 title="second"/>
let color = <paint fill="blue3"/>
let width = <measure w-24/>
let absolute = <abs value--3/>
let design = <choose design={5}/>
let items = <collect>
    <identity<Number> # infer the enclosing List from its items
        value-3
    />
    <identity value-4/>
</collect>
assert(enabled == describe(numeric=1, arg="string1", title="first", enabled=true))
assert(disabled == describe(numeric=-2.5, arg="string2", title="second", enabled=false))
assert(color == Color("blue3"))
assert(width == 24pt)
assert(absolute == 3)
assert(design == 5)
assert(items == [3, 4])
let limit = 5
let is_under_limit = 1
<limit and true
assert(is_under_limit)
fn offset(input: Number, by: Number): Number { return input + by }
mut position = 1
sig measured = <offset input={position} by-4/>
let sample = <Box width={measured * 1pt} h-20/>
sample
animate(position, to=5, duration=1s, ease="linear")
"#;
    let formatted =
        ebi_lang::formatter::format_source("main.ebi", source, Default::default(), 100_000)
            .unwrap();
    let prepared = prepare(&formatted).unwrap();
    assert_eq!(
        prepared.bindings["enabled"],
        Value::String("1 string1 first true".into())
    );
    let sampled = prepared
        .animation
        .sample(Fraction::new(1u64, 2u64))
        .unwrap();
    assert_eq!(sampled[0].layout.width.unwrap().value, Fraction::from(7));
    let error = prepare(
        r#"fn label(title: String): String { return title }
let invalid = <label title-free/>"#,
    )
    .unwrap_err();
    assert!(error.message.contains("not a shorthand value"));
}

#[test]
fn xml_shorthand_checks_the_resolved_signature() {
    let prepared = prepare(
        r#"fn choose_paint(fill: Color | "blue3"): Color | "blue3" { return fill }
let quoted = <choose_paint fill="blue3"/>
let shorthand = <choose_paint fill-blue3/>
let tint = <choose_paint fill="orange3"/>
"#,
    )
    .unwrap();
    for binding in ["quoted", "shorthand"] {
        assert_eq!(prepared.bindings[binding], Value::String("blue3".into()));
    }
    assert_eq!(
        prepared.bindings["tint"],
        Value::Color(ebi_core::Color::parse("orange3").unwrap())
    );

    let declaration = r#"fn typed(width: Length, mode: "small" | "large", enabled: Bool, children: List<Element>): Bool {
    return enabled
}"#;
    for (markup, expected) in [
        ("<typed width-5s mode-small><Box/></typed>", "Length"),
        ("<typed width-10pt mode-other><Box/></typed>", "mode-other"),
        (
            "<typed width-10pt mode-small enabled={[]}><Box/></typed>",
            "Bool",
        ),
        ("<typed width-10pt mode-small>{42}</typed>", "Element"),
    ] {
        let error = prepare(&format!("{declaration}\nlet invalid = {markup}")).unwrap_err();
        assert!(error.message.contains(expected), "{markup}: {error}");
    }
}

#[test]
fn one_utility_can_lower_to_several_distinct_cached_arguments() {
    let prepared = prepare("let child=<Box flex-1/>\nlet parent=<Box w-180 h-60 flex>{child}<Box flex-1/></Box>\nAnimation(children=[parent])\nwait(1s)").unwrap();
    let child = prepared.animation.find("child").unwrap();
    assert_eq!(child.layout.flex_grow, Fraction::from(1));
    assert_eq!(child.layout.flex_shrink, Fraction::from(1));
    let basis = child.layout.flex_basis.unwrap();
    assert_eq!(basis.value, Fraction::from(0));
    assert_eq!(basis.unit, ebi_core::Unit::Length);
    let laid = prepared
        .animation
        .layout(0.into(), 180.into(), 60.into())
        .unwrap();
    let children = laid[0].geometry.children().unwrap();
    assert_eq!(children[0].layout.width.unwrap().value, Fraction::from(90));
    assert_eq!(children[1].layout.width.unwrap().value, Fraction::from(90));
}
