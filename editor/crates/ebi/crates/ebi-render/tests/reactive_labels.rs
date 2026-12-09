#[path = "../../../../../../core/crates/ika/crates/ika-fonts/tests/support/fixture.rs"]
mod font_fixture;
use ebi_core::{Fraction, Viewport};
use ebi_lang::{Engine, MemorySources};
use ebi_render::{Options, Renderer};

fn scene() -> (Renderer, ebi_render::Scene, Options) {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        r#"mut count=0
mut size=14pt
mut typeface=Font(["sans-serif"])
let title=<Text font={typeface} font_size={size}>Count = {count:.0f}</Text>
Animation(children=[title])
<Animation absolute flow="sequence">{animate(count,to=10,duration=1s,ease="linear")}</Animation>
<Animation absolute flow="sequence">{animate(size,to=30pt,duration=1s,ease="linear")}</Animation>
wait(500ms)
animate(typeface,to=Font(["serif"]),duration=0s)
wait(500ms)
"#,
    );
    let animation = Engine::new(Viewport {
        width: 360,
        height: 220,
        dpi: 72,
        ..Default::default()
    })
    .prepare("main.ebi", &files, &Default::default())
    .unwrap()
    .animation;
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(animation).unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    (renderer, scene, options)
}

#[test]
fn reactive_label_frames_shape_only_when_needed_and_survive_reverse_scrubbing() {
    let (mut renderer, scene, options) = scene();
    let first = renderer.render(&scene, 0.into(), &options).unwrap();
    let middle = renderer
        .render(&scene, Fraction::new(1u64, 2u64), &options)
        .unwrap();
    let last = renderer.render(&scene, 1.into(), &options).unwrap();
    assert_ne!(first.rgba, middle.rgba);
    assert_ne!(middle.rgba, last.rgba);
    let states = renderer.states_computed;
    let geometry = renderer.geometries_prepared;
    let replay = renderer.render(&scene, 0.into(), &options).unwrap();
    assert_eq!(replay.rgba, first.rgba);
    assert_eq!(renderer.states_computed, states);
    assert_eq!(renderer.geometries_prepared, geometry);
}

#[test]
fn invalid_signal_content_fails_only_its_frame_and_preserves_previous_cached_text() {
    let mut files = MemorySources::default();
    files.insert("font.ttf", font_fixture::bytes());
    files.insert("main.ebi", "mut words=\"safe\"\nlet title=Text(words,font=Font(\"font.ttf\"))\nAnimation(children=[title])\nwait(1s)\nanimate(words,to=\"Ω\",duration=0s)\nwait(1s)\n");
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(prepared.animation).unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    let good = renderer.render(&scene, 0.into(), &options).unwrap();
    let error = match renderer.render(&scene, 1.into(), &options) {
        Err(error) => error,
        Ok(_) => panic!("expected missing glyph diagnostic"),
    };
    assert!(error.contains("missing glyph"), "{error}");
    assert_eq!(
        renderer.render(&scene, 0.into(), &options).unwrap().rgba,
        good.rgba
    );
}

#[test]
fn changing_text_bounds_reflows_siblings_before_recording_and_picking() {
    let mut files = MemorySources::default();
    files.insert("main.ebi", "mut words=\"short\"\nlet title=Text(words)\nlet marker=Box(width=2*(5pt), height=2*(5pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nlet row=Box(flex_direction=\"row\",children=[title,marker],gap=10pt)\nAnimation(children=[row])\nwait(1s)\nanimate(words,to=\"much longer text\",duration=0s)\nwait(1s)\n");
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(prepared.animation).unwrap();
    let options = Options::for_animation(scene.animation());
    let before = renderer.frame_state(&scene, 0.into(), &options).unwrap();
    let after = renderer.frame_state(&scene, 1.into(), &options).unwrap();
    let before_marker = before.elements()[0]
        .geometry
        .children()
        .unwrap()
        .iter()
        .find(|child| child.id == "marker")
        .unwrap();
    let after_marker = after.elements()[0]
        .geometry
        .children()
        .unwrap()
        .iter()
        .find(|child| child.id == "marker")
        .unwrap();
    assert!(after_marker.position.values[0] > before_marker.position.values[0]);
    assert!(matches!(
        after.elements()[0].geometry.children().unwrap()[0]
            .geometry
            .as_ref(),
        ebi_core::Geometry::Text { pending: false, .. }
    ));
}

#[test]
fn text_and_code_edits_share_typewriter_frames_and_keep_reveal() {
    let mut files = MemorySources::default();
    for (constructor, value) in [
        ("Text(font=Font([\"monospace\"]),text=\"Hello\")", "Text"),
        (
            "Code(lang=\"plain\",code=\"Hello\",font=Font([\"monospace\"]))",
            "Code",
        ),
    ] {
        files.insert(
            "main.ebi",
            format!(
                r#"let title={constructor}
title.write(duration=1s)
title.edit("World",font=Font(["serif"]),duration=1s,animation="type")
wait(500ms)
title.edit(font=Font(["monospace"]))
wait(500ms)
title.uncreate(duration=1s)
"#
            ),
        );
        let prepared = Engine::new(Viewport {
            width: 360,
            height: 220,
            dpi: 72,
            ..Default::default()
        })
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
        let font_edit = prepared.animation.code_views["title"]
            .events
            .values()
            .next_back()
            .unwrap();
        assert_eq!(font_edit.from.document.text, font_edit.to.document.text);
        assert_eq!(font_edit.to.document.text.as_ref(), "World");
        assert_ne!(font_edit.from.options.font, font_edit.to.options.font);
        assert_eq!(font_edit.start, font_edit.end);
        let mut renderer = Renderer::default();
        let scene = renderer.prepare(prepared.animation).unwrap();
        let options = Options::for_animation(scene.animation());
        let mut frames = Vec::new();
        for time in [0u64, 4, 5, 7, 9, 14, 16] {
            let time = Fraction::new(time, 4u64);
            let frame = renderer.render(&scene, time, &options).unwrap();
            frames.push((time, frame));
        }
        assert_eq!(
            frames[0].1.rgba, frames[6].1.rgba,
            "{value} erase should end blank"
        );
        for pair in frames.windows(2) {
            assert_ne!(pair[0].1.rgba, pair[1].1.rgba, "{value} at {}s", pair[1].0);
        }
        let first = renderer.render(&scene, frames[1].0, &options).unwrap();
        assert_eq!(first.rgba, frames[1].1.rgba);
    }
}

#[test]
#[ignore = "manual performance measurement"]
fn reactive_label_benchmark() {
    use std::{hint::black_box, time::Instant};
    let (mut renderer, scene, options) = scene();
    let started = Instant::now();
    for index in 0..30u64 {
        black_box(
            renderer
                .record(&scene, Fraction::new(index, 30u64), &options)
                .unwrap(),
        );
    }
    let cold = started.elapsed();
    let shapes = renderer.geometries_prepared;
    let started = Instant::now();
    for index in (0..30u64).rev() {
        black_box(
            renderer
                .record(&scene, Fraction::new(index, 30u64), &options)
                .unwrap(),
        );
    }
    assert_eq!(renderer.geometries_prepared, shapes);
    let replay = started.elapsed();
    let mut fresh = Renderer::default();
    let started = Instant::now();
    for index in 0..30u64 {
        black_box(
            fresh
                .record(&scene, Fraction::new(index, 30u64), &options)
                .unwrap(),
        );
    }
    eprintln!(
        "reactive label: 30 changing text/size/font samples={cold:?}; cached reverse={replay:?}; new renderer with shared warm outlines={:?}; native paths={shapes}",
        started.elapsed()
    );
}
