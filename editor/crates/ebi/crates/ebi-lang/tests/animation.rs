use ebi_core::{Fraction, Property, Value, verify::Evidence};
use ebi_lang::{Engine, MemorySources, Prepared};
use std::collections::BTreeMap;

fn prepare(text: &str) -> Prepared {
    prepare_in(text, 1920, 1080, Fraction::from(30))
}
fn prepare_in(text: &str, width: u32, height: u32, rate: Fraction) -> Prepared {
    let mut files = MemorySources::default();
    files.insert("main.ebi", format!("{}\nAnimation()", text));
    Engine::new(ebi_core::Viewport {
        width,
        height,
        rate,
        dpi: 72,
    })
    .prepare("main.ebi", &files, &BTreeMap::new())
    .unwrap_or_else(|e| panic!("{e}\n{text}"))
}

#[test]
fn direct_seek_has_no_playback_history() {
    let p = prepare(
        "let marker = Box(id=\"marker\", position=[-40%, 0%], width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nmarker.move_to([40%, 0%], duration=2s, ease=\"linear\")\n",
    );
    let later = p.animation.sample(Fraction::from(2)).unwrap();
    let middle = p.animation.sample(Fraction::from(1)).unwrap();
    let first = p.animation.sample(Fraction::from(0)).unwrap();
    assert!(middle[0].position.values[0].abs() < f64::EPSILON);
    assert!(first[0].position.values[0] < later[0].position.values[0]);
    assert_eq!(later, p.animation.sample(Fraction::from(2)).unwrap());
}
#[test]
fn final_values_hold_past_motion_end() {
    let p = prepare(
        "let marker = Box(id=\"marker\", position=[-40%, 0%], width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nmarker.move_to([40%, 0%], duration=1s, ease=\"linear\")\nwait(2s)\n",
    );
    assert_eq!(
        p.animation.sample(Fraction::from(2)).unwrap()[0]
            .position
            .values[0],
        0.4
    );
}
#[test]
fn multiple_tracks_run_together() {
    let p = prepare(
        "let marker = Box(id=\"marker\", width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\n<Animation absolute flow=\"sequence\">{marker.fade_in(duration=1s, ease=\"linear\") }</Animation>; marker.move_to([40%, 0%], duration=1s, ease=\"linear\")\n",
    );
    assert_eq!(p.animation.tracks["marker"].len(), 2);
    assert_eq!(p.animation.duration, Fraction::from(1));
}
#[test]
fn fade_default_duration() {
    let p = prepare(
        "let marker = Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nmarker.fade_in(duration=1s, ease=\"linear\")\n",
    );
    assert_eq!(p.animation.duration, Fraction::from(1));
}

#[test]
fn manim_ranges_expand_from_the_median_with_matching_curve_and_timing() {
    let p = prepare(
        r#"
let before_range = Box(id="before_range",children=[
    Path(position=[-30pt, 20pt],start=[0pt, 0pt],segments=[{to=[40pt, 0pt]}]),
    Path(position=[10pt, 20pt],start=[0pt, 0pt],segments=[{to=[0pt, 16pt]}])
])
let after_range = Box(id="after_range",children=[
    Path(position=[-30pt, 60pt],start=[0pt, 0pt],segments=[{to=[40pt, 0pt]}]),
    Path(position=[-10pt, 60pt],start=[0pt, 0pt],segments=[{to=[0pt, 16pt]}])
])
wait(300ms)
before_range.expand_x(origin=50%, offset=10pt, duration=400ms, ease="smootherstep")
wait(700ms)
after_range.expand_x(origin=50%, offset=-10pt, duration=300ms, ease="smootherstep")
"#,
    );
    assert_eq!(p.animation.duration, Fraction::new(17u64, 10u64));
    let quarters = [
        Fraction::from(0),
        Fraction::new(53u64, 512u64),
        Fraction::new(1u64, 2u64),
        Fraction::new(459u64, 512u64),
        Fraction::from(1),
    ];
    for (id, start, duration, offset) in [
        (
            "before_range",
            Fraction::new(3u64, 10u64),
            Fraction::new(2u64, 5u64),
            10i32,
        ),
        (
            "after_range",
            Fraction::new(7u64, 5u64),
            Fraction::new(3u64, 10u64),
            -10i32,
        ),
    ] {
        let full = p
            .animation
            .layout(start + duration, Fraction::from(800), Fraction::from(600))
            .unwrap();
        let final_range = full.iter().find(|v| v.id == id).unwrap();
        for (quarter, expected) in quarters.into_iter().enumerate() {
            let time = start + duration * Fraction::new(quarter as u64, 4u64);
            let frame = p
                .animation
                .layout(time, Fraction::from(800), Fraction::from(600))
                .unwrap();
            let range = frame.iter().find(|v| v.id == id).unwrap();
            assert_eq!(range.horizontal.scale, expected, "{id} at {time}s");
            assert_eq!(
                range.horizontal.origin.value,
                Fraction::from(400i32 + offset)
            );
            assert_eq!(
                range.geometry, final_range.geometry,
                "expansion must preserve y coordinates and complete geometry"
            );
            assert_eq!(range.opacity, Fraction::from(1));
        }
    }
}
#[test]
fn not_visible_before_added() {
    let p = prepare(
        "wait(1s)\nlet marker = Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nmarker.fade_in(duration=1s, ease=\"linear\")\n",
    );
    assert!(p.animation.sample(Fraction::from(0)).unwrap().is_empty());
    assert_eq!(
        p.animation.sample(Fraction::from(1)).unwrap()[0].opacity,
        Fraction::from(0)
    );
}
#[test]
fn parent_relative_positions_resize() {
    let p = prepare(
        "let marker = Box(id=\"marker\", position=[-25%, 25%], width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[marker])\n",
    );
    let a = p
        .animation
        .layout(Fraction::from(0), Fraction::from(400), Fraction::from(200))
        .unwrap();
    let b = p
        .animation
        .layout(Fraction::from(0), Fraction::from(800), Fraction::from(600))
        .unwrap();
    assert_eq!(a[0].position.values[0], 68.0);
    assert_eq!(b[0].position.values[0], 168.0);
    assert_eq!(b[0].position.values[1], 418.0);
}
#[test]
fn row_layout_wraps_when_parent_shrinks() {
    let p = prepare(
        "let a = Box(id=\"a\", width=60pt, height=20pt, flex_shrink=0, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nlet b = Box(id=\"b\", width=60pt, height=20pt, flex_shrink=0, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[Box(flex_direction=\"row\",children= [a, b], gap= 10pt, wrap=true)])\n",
    );
    let rows = p
        .animation
        .layout(Fraction::from(0), Fraction::from(100), Fraction::from(100))
        .unwrap();
    let ebi_core::Geometry::Box { children, .. } = rows[0].geometry.as_ref() else {
        panic!()
    };
    assert_eq!(children[1].position.values[1], 30.0);
}
#[test]
fn nested_box_flow_positions_remain_local() {
    let p = prepare(
        "let marker = Box(id=\"marker\", position=[0%, 0%], width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[Box(children= [marker], width= 200pt, height= 100pt, align=Align.Center, position= [20pt, 30pt])])\n",
    );
    let group = p
        .animation
        .layout(Fraction::from(0), Fraction::from(800), Fraction::from(600))
        .unwrap();
    let ebi_core::Geometry::Box { children, .. } = group[0].geometry.as_ref() else {
        panic!()
    };
    assert_eq!(children[0].position.values[0], 68.0);
    assert_eq!(group[0].position.values[1], 30.0);
}
#[test]
fn rational_frame_rate_is_exact() {
    let p = prepare_in("wait(1s)\n", 320, 180, Fraction::new(30000u64, 1001u64));
    assert_eq!(
        p.animation.frame_time(30_000).unwrap(),
        Fraction::from(1001)
    );
}
#[test]
fn visual_assertions_name_objects() {
    let p = prepare(
        "let circle = Box(id=\"circle\", position=[0%, -30%], width=2*(10pt), height=2*(10pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nlet rect = Box(id=\"rect\", position=[0%, 30%], width=64pt, height=64pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nassert(circle.above(rect))\n",
    );
    assert_eq!(p.checks[0].evidence, Evidence::Proved);
    assert!(p.checks[0].message.contains("circle"));
}
#[test]
fn continuous_inside_proof_covers_translation() {
    let p = prepare_in(
        "let marker = Box(id=\"marker\", position=[-40%, 0%], width=2*(5pt), height=2*(5pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nmarker.move_to([40%, 0%], duration=1s, ease=\"cubic_out\")\nassert(always(inside_canvas(marker)))\n",
        200,
        100,
        Fraction::from(30),
    );
    assert_eq!(p.checks[0].evidence, Evidence::Proved);
}
#[test]
fn unsupported_continuous_proof_is_unknown() {
    let p = prepare(
        "let marker = Box(id=\"marker\", width=64pt, height=64pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nmarker.rotate_to(90deg, duration=1s, ease=\"linear\")\ncheck(always(inside_canvas(marker)))\n",
    );
    assert_eq!(p.checks[0].evidence, Evidence::Unknown);
}
#[test]
fn failed_visual_assertion_has_counterexample() {
    let mut files = MemorySources::default();
    files.insert("main.ebi","let circle = Box(id=\"circle\", position=[0%, 40%], width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nlet rect = Box(id=\"rect\", position=[0%, -40%], width=64pt, height=64pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nassert(circle.above(rect))\n\nAnimation()");
    let e = Engine::default()
        .prepare("main.ebi", &files, &BTreeMap::new())
        .unwrap_err();
    assert_eq!(e.code, "S350");
    assert!(e.message.contains("circle") && e.message.contains("rect") && e.message.contains("0s"));
    assert_eq!(e.span.line, 3);
}
#[test]
fn overlapping_writers_fail_atomically() {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        "let marker = Box(id=\"marker\", width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\n<Animation absolute flow=\"sequence\">{marker.fade_in(duration=1s, ease=\"linear\") }</Animation>; marker.fade_out(duration=1s, ease=\"linear\")\n",
    );
    let e = Engine::default()
        .prepare("main.ebi", &files, &BTreeMap::new())
        .unwrap_err();
    assert_eq!(e.code, "S304");
    assert!(e.message.contains("overlapping"));
}
#[test]
fn sequential_properties_have_indexed_tracks() {
    let p = prepare(
        "let marker = Box(id=\"marker\", width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nrepeat 4 { marker.fade_in(duration=1s, ease=\"linear\") }\n",
    );
    assert_eq!(p.animation.tracks["marker"][&Property::Opacity].len(), 4);
    assert!(matches!(p.bindings["marker"], Value::Element(_)));
}

#[test]
fn external_viewports_revalidate_required_contracts() {
    let p = prepare_in(
        "let marker=Box(id=\"marker\", width=2*(20pt), height=2*(20pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[marker])\nassert(inside_canvas(marker))\n",
        200,
        100,
        Fraction::from(30),
    );
    assert!(p.animation_for_viewport(400, 200).is_ok());
    let e = p.animation_for_viewport(10, 10).unwrap_err();
    assert_eq!(e.code, "S350");
    assert!(e.message.contains("10 × 10") && e.message.contains("marker"));
}

#[test]
fn taffy_flex_layout_aligns_distributes_and_resizes() {
    let p = prepare(
        "let a=Box(id=\"a\", width=2*(10pt), height=2*(10pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nlet b=Box(id=\"b\", width=40pt, height=40pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[Box(flex_direction=\"row\",children=[a,b],width=100%,height=100pt,padding=10pt,justify=Justify.SpaceBetween,align=Align.Center,wrap=false)])",
    );
    for (width, expected) in [(200, 170.), (300, 270.)] {
        let layout = p
            .animation
            .layout(
                Fraction::from(0),
                Fraction::from(width),
                Fraction::from(100),
            )
            .unwrap();
        let ebi_core::Geometry::Box { children, .. } = layout[0].geometry.as_ref() else {
            panic!()
        };
        assert_eq!(children[0].position.values, [10., 40.]);
        assert_eq!(children[1].position.values, [expected - 20., 30.]);
    }
}
#[test]
fn column_layout_supports_spacing_and_cross_axis_alignment() {
    let p = prepare(
        "let a=Box(width=20pt, height=20pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nlet b=Box(width=40pt, height=40pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[Box(flex_direction=\"column\",children=[a,b],width=100pt,height=200pt,padding=10pt,justify=Justify.SpaceEvenly,align=Align.Center)])",
    );
    let layout = p
        .animation
        .layout(Fraction::from(0), Fraction::from(100), Fraction::from(200))
        .unwrap();
    let ebi_core::Geometry::Box { children, .. } = layout[0].geometry.as_ref() else {
        panic!()
    };
    assert_eq!(children[0].position.values, [40., 50.]);
    assert_eq!(children[1].position.values, [30., 110.]);
}
#[test]
fn box_flow_respects_padding_and_end_alignment() {
    let p = prepare(
        "let marker=Box(width=2*(5pt), height=2*(5pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[Box(flex_direction=\"column\",children=[marker],width=100pt,height=100pt,padding=10pt,align=Align.End,justify=Justify.End)])",
    );
    let layout = p
        .animation
        .layout(Fraction::from(0), Fraction::from(100), Fraction::from(100))
        .unwrap();
    let ebi_core::Geometry::Box { children, .. } = layout[0].geometry.as_ref() else {
        panic!()
    };
    assert_eq!(children[0].position.values, [80., 80.]);
}

#[test]
fn manim_title_overshoot_is_per_motion_and_does_not_invalidate_continuous_proofs() {
    let p = prepare(
        r#"
let title=Box(id="title", width=10pt, height=10pt, position=[0pt, 12pt], fill=Color("light1"), x_align=Align.Center, y_align=Align.Center)
let labels=Box(id="labels", width=10pt, height=10pt, fill=Color("light1"), x_align=Align.Center, y_align=Align.Center)
<Animation absolute flow="sequence">{title.fade_in(duration=300ms, ease="overshoot") }</Animation>
<Animation absolute flow="sequence">{title.move_to([0pt, 0pt], duration=300ms, ease="overshoot") }</Animation>
labels.fade_in(duration=300ms, ease="smootherstep")
check(always(inside_canvas(title)))
"#,
    );
    let frame = p.animation.sample(Fraction::new(9u64, 40u64)).unwrap();
    let title = frame.iter().find(|e| e.id == "title").unwrap();
    assert!(
        title.position.values[1] < 0.,
        "title must pass its final position before settling"
    );
    assert_eq!(title.opacity, Fraction::from(1));
    let labels = frame.iter().find(|e| e.id == "labels").unwrap();
    assert_eq!(labels.opacity, Fraction::new(459u64, 512u64));
    assert_eq!(p.checks[0].evidence, Evidence::Unknown);
    let end = p.animation.sample(Fraction::new(3u64, 10u64)).unwrap();
    assert_eq!(
        end.iter()
            .find(|e| e.id == "title")
            .unwrap()
            .position
            .values[1],
        0.
    );
}
