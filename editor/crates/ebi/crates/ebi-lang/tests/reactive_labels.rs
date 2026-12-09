use ebi_core::{Fraction, Geometry, Property, Value};
use ebi_lang::{Engine, MemorySources};

#[test]
fn label_content_font_and_font_size_follow_the_same_retained_timeline() {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        r#"mut count=0
sig words="value={count:.0f}"
mut typeface=Font(["sans-serif"])
mut size=16pt
let title=Text(words,font=typeface,font_size=size)
Animation(children=[title])
<Animation absolute flow="sequence">{animate(count,to=10,duration=1s,ease="linear") }</Animation>
<Animation absolute flow="sequence">{animate(size,to=32pt,duration=1s,ease="linear") }</Animation>
wait(500ms)
animate(typeface,to=Font(["monospace"]),duration=0s)
wait(500ms)
"#,
    );
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let title = prepared.animation.find("title").unwrap();
    assert_eq!(
        prepared
            .animation
            .sample_property(title, Property::Text, 0.into())
            .unwrap()
            .string()
            .unwrap(),
        "value=0"
    );
    assert_eq!(
        prepared
            .animation
            .sample_property(title, Property::Text, 1.into())
            .unwrap()
            .string()
            .unwrap(),
        "value=10"
    );
    let half = Fraction::new(1u64, 2u64);
    assert_eq!(
        prepared
            .animation
            .sample_property(title, Property::FontSize, half)
            .unwrap()
            .number()
            .unwrap()
            .value,
        24.into()
    );
    let Value::Font(font) = prepared
        .animation
        .sample_property(title, Property::Font, half)
        .unwrap()
    else {
        panic!("font")
    };
    assert_eq!(
        font,
        ebi_core::Font::family("monospace", "monospace").unwrap()
    );
    let sampled = prepared.animation.sample(1.into()).unwrap();
    assert!(matches!(
        sampled[0].geometry.as_ref(),
        Geometry::Text { pending: true, .. }
    ));
    assert!(
        ebi_core::verify::bounds(&sampled[0])
            .unwrap_err()
            .contains("unresolved")
    );
}

#[test]
fn formatted_strings_can_feed_markup_labels_without_explicit_sig_bindings() {
    let mut files = MemorySources::default();
    files.insert("main.ebi", "mut count=1\nlet title=<Text>count={count}</Text>\nAnimation(children=[title])\nwait(1s)\nanimate(count,to=2,duration=0s)\nwait(1s)\n");
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let title = prepared.animation.find("title").unwrap();
    assert_eq!(
        prepared
            .animation
            .sample_property(title, Property::Text, 0.into())
            .unwrap()
            .string()
            .unwrap(),
        "count=1"
    );
    assert_eq!(
        prepared
            .animation
            .sample_property(title, Property::Text, 1.into())
            .unwrap()
            .string()
            .unwrap(),
        "count=2"
    );
}

#[test]
fn assignments_change_live_label_content_and_font_at_the_sequence_position() {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        r#"mut greeting = "Hello world"
mut typeface = Font(["monospace"])
let title = <Text font={typeface}>{greeting}</Text>
title.write(duration=1s)
animate(greeting, to="Temporary", duration=0s)
wait(1s)
greeting = "Hello world"
wait(1s)
greeting = "¡Hola, mundo!"
typeface = Font(["serif"])
assert(greeting == "¡Hola, mundo!")
wait(1s)
title.uncreate(duration=1s)
"#,
    );
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let animation = &prepared.animation;
    assert_eq!(animation.duration, 5.into());
    let title = animation.find("title").unwrap();
    for (second, greeting, family) in [
        (0, "Hello world", "monospace"),
        (1, "Temporary", "monospace"),
        (2, "Hello world", "monospace"),
        (3, "¡Hola, mundo!", "serif"),
    ] {
        assert_eq!(
            animation
                .sample_property(title, Property::Text, second.into())
                .unwrap()
                .string()
                .unwrap(),
            greeting
        );
        assert_eq!(
            animation
                .sample_property(title, Property::Font, second.into())
                .unwrap(),
            Value::Font(ebi_core::Font::family(family, family).unwrap())
        );
    }
}

#[test]
fn label_factories_preserve_signal_arguments_and_dynamic_fonts() {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        r#"mut typeface=Font(["sans-serif"])
mut count=1
fn<sig> make_label(sig words:String,sig font:Font):Element {
    return Text(words,font=font)
}

let title=make_label("count={count}",typeface)
Animation(children=[title])
wait(1s)
animate(typeface,to=Font(["monospace"]),duration=0s)
animate(count,to=2,duration=0s)
wait(1s)
"#,
    );
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let Value::Element(title) = &prepared.bindings["title"] else {
        panic!("label")
    };
    assert_eq!(
        prepared
            .animation
            .sample_property(title, Property::Text, 1.into())
            .unwrap()
            .string()
            .unwrap(),
        "count=2"
    );
    let Value::Font(font) = prepared
        .animation
        .sample_property(title, Property::Font, 1.into())
        .unwrap()
    else {
        panic!("font")
    };
    assert_eq!(
        font,
        ebi_core::Font::family("monospace", "monospace").unwrap()
    );
}
#[test]
fn native_alignment_arguments_accept_typed_signal_values() {
    let mut files = MemorySources::default();
    files.insert("main.ebi", "mut alignment=Align.Start\nlet title=Text(\"aligned\",x_align=alignment,y_align=alignment)\nAnimation(children=[title])\nwait(1s)\nanimate(alignment,to=Align.End,duration=0s)\nwait(1s)\n");
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let title = prepared.animation.find("title").unwrap();
    for property in [Property::XAlign, Property::YAlign] {
        let Value::Variant { tag, .. } = prepared
            .animation
            .sample_property(title, property, 1.into())
            .unwrap()
        else {
            panic!("typed alignment")
        };
        assert_eq!(tag, "End");
    }
}

#[test]
fn text_constructor_getter_and_setter_share_language_string_allocations() {
    use std::sync::Arc;
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        "let words=\"Shared authored text\"\nlet label=Text(words)\nAnimation(children=[label])",
    );
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let Value::String(words) = &prepared.bindings["words"] else {
        panic!("String")
    };
    let source = prepared.animation.find("label").unwrap();
    let Geometry::Text { text, .. } = source.geometry.as_ref() else {
        panic!("Text")
    };
    assert!(
        Arc::ptr_eq(words, text),
        "construction must retain the language string allocation"
    );
    let Value::String(getter) = source.property(Property::Text).unwrap() else {
        panic!("String")
    };
    assert!(Arc::ptr_eq(words, &getter));
    let mut changed = source.clone();
    let replacement: Arc<str> = "Changed text".into();
    changed
        .set(Property::Text, Value::String(replacement.clone()))
        .unwrap();
    let Geometry::Text { text, pending, .. } = changed.geometry.as_ref() else {
        panic!("Text")
    };
    assert!(Arc::ptr_eq(text, &replacement));
    assert!(*pending);
    assert_eq!(
        words.as_ref(),
        "Shared authored text",
        "COW mutation must leave the authored source intact"
    );
}

#[test]
fn conditional_signals_switch_branches_without_sampling_the_inactive_branch() {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        r#"
mut divisor = 0
sig size = divisor == 0 ? 12pt : 24pt / divisor
let title = Text("Conditional", font_size=size)
let panel = Box(width=divisor == 0 ? 80pt : 50%)
Animation(children=[title, panel])
wait(1s)
animate(divisor, to=1, duration=0s)
wait(1s)
"#,
    );
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let title = prepared.animation.find("title").unwrap();
    let panel = prepared.animation.find("panel").unwrap();
    for (time, size, width) in [(0, 12, "80pt"), (1, 24, "50%"), (0, 12, "80pt")] {
        let sampled = prepared
            .animation
            .sample_property(title, Property::FontSize, time.into())
            .unwrap();
        assert_eq!(sampled.number().unwrap().value, Fraction::from(size));
        let sampled_width = prepared
            .animation
            .sample_property(panel, Property::Width, time.into())
            .unwrap();
        assert_eq!(
            sampled_width.number().unwrap(),
            ebi_core::Number::parse(width).unwrap()
        );
    }
}
