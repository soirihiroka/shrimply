use ebi_core::{Fraction, Property, Unit, Vec2, Viewport};
use ebi_lang::{Engine, MemorySources};

fn prepare(source: &str) -> Result<ebi_lang::Prepared, ebi_core::Diagnostic> {
    let mut files = MemorySources::default();
    files.insert("main.ebi", format!("{}\nAnimation()", source));
    Engine::new(Viewport {
        width: 200,
        height: 120,
        dpi: 72,
        ..Default::default()
    })
    .prepare("main.ebi", &files, &Default::default())
}
const CONTENT: &str = r#"let first=Box(width=20pt, height=20pt, x_align=Align.Start, y_align=Align.Start, fill=Color("light1"))
let last=Box(width=20pt, height=20pt, position=[0pt, 80pt], x_align=Align.Start, y_align=Align.Start, fill=Color("light1"))
let spacer=Box(width=20pt,height=3*20pt)
let clip=Box(overflow="auto",width=100pt,height=60pt,children=[first,spacer,last])
Animation(children=[clip])
"#;

#[test]
fn bounded_scroll_methods_use_normal_tracks_and_resolve_percentages_after_resize() {
    let prepared = prepare(&format!(
        "{CONTENT}clip.scroll_to(to=[0pt, 500pt],duration=1s,ease=\"linear\")\nwait(1s)\n"
    ))
    .unwrap();
    let clip = prepared.animation.find("clip").unwrap();
    assert_eq!(
        prepared
            .animation
            .sample_property(clip, Property::Scroll, Fraction::new(1u64, 2u64))
            .unwrap()
            .vec2()
            .unwrap(),
        Vec2 {
            values: [0., 20.],
            unit: Unit::Length
        }
    );
    let sampled = prepared
        .animation
        .layout(1.into(), 200.into(), 120.into())
        .unwrap();
    assert_eq!(sampled[0].layout.scroll.unwrap().values, [0., 40.]);
    assert_eq!(prepared.animation.duration, 2.into());
    let relative = CONTENT.replace("height=60pt", "height=50%");
    let percent = prepare(&format!(
        "{relative}clip.scroll_to(to=[0%, 100%],duration=1s)\n"
    ))
    .unwrap();
    assert_eq!(
        percent
            .animation
            .layout(1.into(), 200.into(), 120.into())
            .unwrap()[0]
            .layout
            .scroll
            .unwrap()
            .values,
        [0., 40.]
    );
    assert_eq!(
        percent
            .animation
            .layout(1.into(), 200.into(), 160.into())
            .unwrap()[0]
            .layout
            .scroll
            .unwrap()
            .values,
        [0., 20.]
    );
}

#[test]
fn scroll_signal_and_code_line_targets_are_supported() {
    let source = r#"mut offset:List<Length,2>=[0pt, 0pt]
let shape=Box(width=20pt, height=20pt, position=[0pt, 80pt], x_align=Align.Start, y_align=Align.Start, fill=Color("light1"))
let spacer=Box(width=20pt,height=80pt)
let clip=Box(overflow="auto",width=100pt,height=60pt,children=[spacer,shape],scroll=offset)
Animation(children=[clip])
animate(offset,to=[0pt, 40pt],duration=1s,ease="linear")
"#;
    let prepared = prepare(source).unwrap();
    assert_eq!(
        prepared
            .animation
            .layout(Fraction::new(1u64, 2u64), 200.into(), 120.into())
            .unwrap()[0]
            .layout
            .scroll
            .unwrap()
            .values,
        [0., 20.]
    );
    let code = prepare(
        r#"let view=Code(code=r"""a=1
b=2
c=3
d=4
e=5
f=6
g=7
h=8
i=9
j=10
""",lang="python",width=100pt,height=40pt,font_size=10pt,line_height=12pt,line_numbers=false)
Animation(children=[view])
view.scroll_to(line=6,align="start",duration=1s,ease="linear")
"#,
    )
    .unwrap();
    let track = code.animation.find("view").unwrap();
    assert_eq!(
        code.animation
            .sample_property(track, Property::Scroll, 1.into())
            .unwrap()
            .vec2()
            .unwrap()
            .values,
        [0., 60.]
    );
}

#[test]
fn invalid_viewports_and_ambiguous_scroll_targets_fail_with_helpful_errors() {
    for (source, expected) in [
        (
            "let c=Text(\"leaf\")\nc.scroll_to(to=[0pt, 1pt])",
            "requires a container",
        ),
        (
            "let v=Box(overflow=\"auto\",width=10pt,height=10pt,children=[])\nv.scroll_to(to=[0pt, 0pt],y=2pt)",
            "one target",
        ),
        (
            "let v=Box(overflow=\"auto\",width=10pt,height=10pt,children=[])\nv.scroll_to(line=2)",
            "require Code",
        ),
    ] {
        let error = prepare(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error}");
    }
}

#[test]
fn bound_code_ranges_scroll_their_visible_interval_and_reject_stale_or_cross_view_sources() {
    const VIEW: &str = r#"let view=<Code lang="python" width={100pt} height={40pt} font_size={10pt} line_height={12pt}>
a=1
b=2
c=3
d=4
e=5
def target():
    one=1
    return one
f=6
g=7
h=8
i=9
</Code>
Animation(children=[view])
let selected=view.range(name="target")
"#;
    let prepared = prepare(&format!("{VIEW}selected.scroll_to(align=\"start\",duration=1s,ease=\"linear\")\nview.scroll_to(range=selected,align=\"end\",duration=1s,ease=\"linear\")")).unwrap();
    let view = prepared.animation.find("view").unwrap();
    for (time, expected) in [(1u64, 60.), (2u64, 56.)] {
        let offset = prepared
            .animation
            .sample_property(view, Property::Scroll, time.into())
            .unwrap()
            .vec2()
            .unwrap();
        assert_eq!(offset.values, [0., expected]);
    }
    for (body, expected) in [
        (
            "selected.edit(code=r\"def target():\\n    return 2\",duration=0s)\nselected.scroll_to()",
            "stale",
        ),
        (
            "let other=Code(code=\"x=1\",lang=\"python\",width=100pt,height=40pt)\nother.scroll_to(range=selected)",
            "belongs to",
        ),
        ("view.scroll_to(scope=\"target\")", "scope"),
    ] {
        let error = prepare(&format!("{VIEW}{body}")).unwrap_err();
        assert!(error.message.contains(expected), "{error}");
    }
}

#[test]
fn source_range_scroll_targets_follow_native_wrap_rows_blank_lines_and_fold_headers() {
    use ebi_core::{Geometry, verify};
    fn visible(prepared: &ebi_lang::Prepared, expected: impl Fn(&str) -> bool) -> f64 {
        let elements = prepared
            .animation
            .layout_with(1.into(), 200.into(), 120.into(), |element, time| {
                ebi_data::code::view::resolve_pending(element, time)?;
                ebi_data::font::resolve_pending(element)
            })
            .unwrap();
        let view = &elements[0];
        let scroll = view.layout.scroll.unwrap().values[1];
        assert!(
            scroll > 100.,
            "wrapped source rows must replace logical-line approximation: {scroll}"
        );
        let children = view.geometry.children().unwrap();
        let token=children.iter().find(|child| matches!(child.geometry.as_ref(), Geometry::Text { text,.. } if expected(text))).expect("target remains a visible native text token");
        let bounds = verify::bounds(token).unwrap();
        // Font outlines can overhang their typographic row by a small amount.
        assert!(
            bounds.min.values[1] - scroll >= -2. && bounds.max.values[1] - scroll <= 42.,
            "target must be inside the viewport after native row scrolling: {:?}, scroll={scroll}",
            bounds
        );
        scroll
    }
    let prefix = format!("{}B", "A".repeat(149));
    let tail = "tail\n".repeat(12);
    let view = |content: &str, language: &str| {
        format!(
            "let view=<Code lang=\"{language}\" width={{100pt}} height={{40pt}} font_size={{12pt}} line_height={{18pt}} whitespace-pre-wrap wrap-anywhere>\n{content}</Code>\nAnimation(children=[view])\n"
        )
    };
    let source = view(&format!("{prefix}\nTARGET\n{tail}"), "plain");
    let targeted = prepare(&format!(
        "{source}view.range(line=2).scroll_to(align=\"start\",duration=1s,ease=\"linear\")"
    ))
    .unwrap();
    visible(&targeted, |text| text == "TARGET");
    let padded = prepare(&format!(
        "{}view.range(line=2).scroll_to(align=\"end\",duration=1s,ease=\"linear\")",
        source.replace("height={40pt}", "height={40pt} padding={10pt}")
    ))
    .unwrap();
    visible(&padded, |text| text == "TARGET");
    let character = prepare(&format!(
        "{source}view.range(character=150).scroll_to(align=\"start\",duration=1s,ease=\"linear\")"
    ))
    .unwrap();
    visible(&character, |text| text.ends_with('B'));
    let blank = prepare(&format!(
        "{}view.range(line=2).scroll_to(align=\"start\",duration=1s,ease=\"linear\")",
        view(&format!("{prefix}\n\nTARGET\n{tail}"), "plain")
    ))
    .unwrap();
    visible(&blank, |text| text == "TARGET");
    let folded=prepare(&format!("{}view.range(name=\"target\").fold(duration=0s)\nview.range(regex=\"inside\",occurrence=1).scroll_to(align=\"start\",duration=1s,ease=\"linear\")",view(&format!("{prefix}\ndef target():\n    inside=1\n    return inside\n{tail}"),"python"))).unwrap();
    visible(&folded, |text| text == "def");
}

#[test]
fn scrolling_collapsed_source_whitespace_uses_its_native_visible_row() {
    for mode in ["normal", "pre-line"] {
        let source = format!(
            r#"let view=<Code code={{r"    hello          world    "}} lang="plain" width={{50pt}} height={{20pt}} whitespace-{mode}/>
Animation(children=[view])
view.range(character=2).scroll_to(duration=100ms)
view.range(character=12).scroll_to(duration=100ms)
view.range(character=27).scroll_to(duration=100ms)
wait(1s)"#
        );
        prepare(&source).unwrap();
    }
}

#[test]
fn ordinary_container_overflow_shorthand_and_axis_overrides_are_explicit() {
    use ebi_core::Overflow;
    let prepared = prepare(r#"let pane=<Box width={100pt} height={60pt} overflow="scroll" overflow_x="hidden" overflow_y="auto" fill="light1" x_align={Align.Center} y_align={Align.Center}>
        <Box width={200pt} height={120pt} fill="light1" x_align={Align.Center} y_align={Align.Center}/>
    </Box>
    let plain=<Box width={100pt} height={60pt}><Box width={2*(32pt)} height={2*(32pt)} rounded-full fill="light1" x_align={Align.Center} y_align={Align.Center}/></Box>
    let clipped=<Box width={100pt} height={60pt} overflow-hidden overflow-y-scroll><Box width={2*(32pt)} height={2*(32pt)} rounded-full fill="light1" x_align={Align.Center} y_align={Align.Center}/></Box>
    Animation(children=[pane])
    Animation(children=[plain])
    Animation(children=[clipped])
    wait(1s)"#).unwrap();
    let pane = &prepared.animation.find("pane").unwrap().layout;
    assert_eq!(pane.overflow_x, Overflow::Hidden);
    assert_eq!(pane.overflow_y, Overflow::Auto);
    assert!(pane.scroll.is_some());
    let plain = &prepared.animation.find("plain").unwrap().layout;
    assert_eq!(plain.overflow_x, Overflow::Visible);
    assert_eq!(plain.overflow_y, Overflow::Visible);
    assert!(plain.scroll.is_none());
    let clipped = &prepared.animation.find("clipped").unwrap().layout;
    assert_eq!(clipped.overflow_x, Overflow::Hidden);
    assert_eq!(clipped.overflow_y, Overflow::Scroll);
}

#[test]
fn overflow_errors_explain_required_container_and_dimensions() {
    for (source, reason) in [
        (
            r#"let x=Text("leaf", width=20pt, height=20pt, overflow="hidden")"#,
            "no scrollable children",
        ),
        (
            r#"let x=Box(children=[],width=20pt,height=20pt,scroll=[0pt, 1pt])"#,
            "scroll requires overflow",
        ),
        (
            r#"let x=ScrollView(children=[],width=20pt,height=20pt)"#,
            "ScrollView",
        ),
    ] {
        let error = prepare(source).unwrap_err();
        assert!(error.message.contains(reason), "{source}: {error}");
    }
    let error =
        prepare(r#"let x=Box(children=[],width=20pt,height=20pt,overflow="overlay")"#).unwrap_err();
    assert_eq!(error.code, "S106");
    assert!(
        error
            .message
            .contains(&format!("expected {}", ebi_core::Overflow::ty())),
        "{error}"
    );
    assert!(error.message.contains("found \"overlay\""), "{error}");
}

#[test]
fn heterogeneous_flow_uses_intrinsic_paint_and_explicit_leaf_boxes() {
    use ebi_core::{math::to_f64, verify};
    let prepared=prepare(r#"let dot_shape=<Box width={40pt} height={40pt} padding={4pt} rounded-full fill="light1" x_align={Align.Center} y_align={Align.Center}/>
let label=<Text font_size={12pt} padding={4pt}>Label</Text>
let rect=<Box width={40pt} height={40pt} fill="light1" x_align={Align.Center} y_align={Align.Center}/>
let code=<Code lang="python" font_size={10pt}>value = 1</Code>
let xs=LinearScale(domain=[0, 1],range=[0pt, 40pt])
let ys=LinearScale(domain=[0, 1],range=[0pt, 40pt])
let plot=Scatter(data=[{x=0.5,y=0.5}],x_scale=xs,y_scale=ys,radius=2pt)
let plot_box=<Box width={40pt} height={40pt}>{plot}</Box>
let row=<Box flex flex-row width={600pt} height={60pt} gap={8pt} wrap={false}>{dot_shape}{label}{rect}{code}{plot_box}</Box>
let column=<Box flex flex-col width={100pt} height={120pt} gap={8pt} position={[0pt, 70pt]}><Box width={2*(6pt)} height={2*(6pt)} rounded-full fill="light1" x_align={Align.Center} y_align={Align.Center}/><Text font_size={10pt}>Next</Text></Box>
Animation(children=[row])
Animation(children=[column])
wait(1s)"#).unwrap();
    let laid = prepared
        .animation
        .layout_with(0.into(), 800.into(), 300.into(), ebi_data::resolve_pending)
        .unwrap();
    let row = laid.iter().find(|item| item.id == "row").unwrap();
    let children = row.geometry.children().unwrap();
    let mut right = f64::NEG_INFINITY;
    for child in children {
        let bounds = verify::bounds(child).unwrap();
        assert!(
            bounds.min.values[0] >= right,
            "{} overlaps preceding painted item",
            child.id
        );
        right = bounds.max.values[0];
    }
    let dot_shape = &children[0];
    assert_eq!(
        dot_shape
            .property(Property::Radius)
            .unwrap()
            .number()
            .unwrap()
            .value,
        20.into(),
        "rounded Box radius follows its allocated layout dimensions"
    );
    assert_eq!(to_f64(dot_shape.layout.width.unwrap().value).unwrap(), 40.);
    let column = laid.iter().find(|item| item.id == "column").unwrap();
    let children = column.geometry.children().unwrap();
    assert!(
        verify::bounds(&children[1]).unwrap().min.values[1]
            > verify::bounds(&children[0]).unwrap().max.values[1]
    );
}

#[test]
fn unstyled_box_fills_available_width_and_measures_block_height() {
    let prepared = prepare(
        r#"let pane=<Box padding={3pt} gap={7pt}>
    <Box width={20pt} height={20pt} fill="light1" x_align={Align.Center} y_align={Align.Center}/>
    <Box width={30pt} height={30pt} fill="light1" x_align={Align.Center} y_align={Align.Center}/>
</Box>
let empty=<Box/>
Animation(children=[pane])
Animation(children=[empty])
wait(1s)"#,
    )
    .unwrap();
    for width in [200u64, 320] {
        let laid = prepared
            .animation
            .layout_with(
                0.into(),
                width.into(),
                120.into(),
                ebi_data::resolve_pending,
            )
            .unwrap();
        let pane = laid.iter().find(|item| item.id == "pane").unwrap();
        assert_eq!(pane.layout.width.unwrap().value, width.into());
        assert_eq!(pane.layout.height.unwrap().value, 63.into());
        assert_eq!(
            pane.fill,
            ebi_core::Color::parse("transparent").unwrap().into()
        );
        let children = pane.geometry.children().unwrap();
        assert_eq!(
            ebi_core::verify::bounds(&children[0]).unwrap().min.values,
            [3., 3.]
        );
        assert_eq!(
            ebi_core::verify::bounds(&children[1]).unwrap().min.values,
            [3., 30.]
        );
        let empty = laid.iter().find(|item| item.id == "empty").unwrap();
        assert_eq!(empty.layout.height.unwrap().value, 0.into());
    }
}

#[test]
fn automatic_height_percent_cycle_fails_with_the_parent_constraint_reason() {
    let prepared = prepare(
        r#"let pane=<Box><Box height={50%}/></Box>
Animation(children=[pane])
wait(1s)"#,
    )
    .unwrap();
    let error = prepared
        .animation
        .layout_with(0.into(), 200.into(), 120.into(), ebi_data::resolve_pending)
        .unwrap_err();
    assert!(
        error.contains("automatic-height Box") && error.contains("set the parent's height"),
        "{error}"
    );
}

#[test]
fn auto_flex_scroll_width_fits_content_and_controls_the_rows() {
    let prepared = prepare(
        r#"fn Row(content_width: Length): Element {
    return <Box shrink-0 p-4><Box width={content_width} h-40 /></Box>
}
let pane=<Box flex-col h-80 p-6 gap-4 overflow-y-auto scroll={[0%, 100%]} x_align={Align.Center}>
    {Row(50pt)}
    {Row(80pt)}
    <Box w-50% shrink-0 p-4><Box w-10 h-40 /></Box>
    <Box absolute w-160 h-1 />
</Box>
pane
wait(1s)"#,
    )
    .unwrap();
    for width in [200u64, 320] {
        let laid = prepared
            .animation
            .layout(0.into(), width.into(), 160.into())
            .unwrap();
        let pane = &laid[0];
        assert_eq!(pane.layout.width.unwrap().value, 100.into());
        assert_eq!(pane.position.values[0], (width as f64 - 100.) / 2.);
        let children = pane.geometry.children().unwrap();
        for (row, width) in children.iter().zip([88, 88, 44]) {
            assert_eq!(row.layout.width.unwrap().value, width.into());
            assert_eq!(row.layout.height.unwrap().value, 48.into());
        }
        assert_eq!(pane.layout.scroll_range[1], 84.);
    }
}

#[test]
fn flex_resizing_remeasures_nested_percentage_constraints() {
    let prepared = prepare(
        r#"let left=<Box flex_grow={1} flex_shrink={1}><Box width={100%} height={20pt} fill="light1" x_align={Align.Center} y_align={Align.Center}/></Box>
let right=<Box flex_grow={1} flex_shrink={1}><Box width={100%} height={30pt} fill="light1" x_align={Align.Center} y_align={Align.Center}/></Box>
let pane=<Box flex_direction="row" width={200pt}>{left}{right}</Box>
Animation(children=[pane])
wait(1s)"#,
    )
    .unwrap();
    let laid = prepared
        .animation
        .layout_with(0.into(), 200.into(), 120.into(), ebi_data::resolve_pending)
        .unwrap();
    let pane = &laid[0];
    assert_eq!(pane.layout.height.unwrap().value, 30.into());
    for child in pane.geometry.children().unwrap() {
        assert_eq!(child.layout.width.unwrap().value, 100.into());
        let rect = &child.geometry.children().unwrap()[0];
        assert_eq!(
            rect.layout.width.unwrap().value,
            100.into(),
            "percentage width must use the allocated flex width"
        );
        assert!(matches!(
            rect.geometry.as_ref(),
            ebi_core::Geometry::Box { .. }
        ));
        assert_eq!(rect.layout.width.unwrap().value, 100.into());
    }
}

#[test]
fn full_width_uses_parent_content_width_and_shrinks_in_a_flex_row() {
    let prepared = prepare(
        r#"let texture = Texture(size=[2, 1], fill=Color("blue3"))
let frame = <Box w-full flex-col p-12 gap-4 overflow-x-auto>
    <Box w-full h-20 border-4 border-blue3/>
    <Box width={100%} h-20/>
    <Box w-full flex-row p-8 gap-4>
        <Box w-full border-2 border-blue3><Box w-full h-20/></Box>
        <Box w-40 h-20 shrink-0/>
    </Box>
    <Box w-full flex-row>
        <Box w-full h-20 flex_shrink={0.25}/>
        <Box w-full h-20 flex_shrink={0.25}/>
    </Box>
    <Image w-full src={texture} scale={0.5}/>
    <Box w-full flex-row>
        <Box w-full><Image w-full src={texture}/></Box>
        <Box w-full h-20 flex_basis={100%}/>
    </Box>
</Box>
frame
wait(1s)"#,
    )
    .unwrap();
    for width in [200u64, 320] {
        let laid = prepared
            .animation
            .layout(0.into(), width.into(), 160.into())
            .unwrap();
        let frame = &laid[0];
        let children = frame.geometry.children().unwrap();
        for child in children.iter().take(4) {
            assert_eq!(child.layout.width.unwrap().value, (width - 24).into());
            assert_eq!(child.position.values[0], 12.);
        }
        let row = children[2].geometry.children().unwrap();
        let nested = &row[0].geometry.children().unwrap()[0];
        for item in [&row[0], nested] {
            assert_eq!(item.layout.width.unwrap().value, (width - 84).into());
        }
        assert_eq!(row[1].layout.width.unwrap().value, 40.into());
        let fractional_row = children[3].geometry.children().unwrap();
        let allocated = (width - 24) * 3 / 4;
        for item in fractional_row {
            assert_eq!(item.layout.width.unwrap().value, allocated.into());
        }
        assert_eq!(fractional_row[1].position.values[0], allocated as f64);
        let ebi_core::Geometry::Media {
            width: rendered_width,
            height,
            ..
        } = children[4].geometry.as_ref()
        else {
            panic!("expected image");
        };
        assert_eq!(*rendered_width, (width - 24).into());
        assert_eq!(*height, ((width - 24) / 2).into());
        let fitted_row = children[5].geometry.children().unwrap();
        let half_width = (width - 24) / 2;
        for item in fitted_row {
            assert_eq!(item.layout.width.unwrap().value, half_width.into());
        }
        let fitted_image = &fitted_row[0].geometry.children().unwrap()[0];
        assert_eq!(fitted_image.layout.width.unwrap().value, half_width.into());
        assert_eq!(
            children[5].layout.height.unwrap().value,
            (half_width / 2).into()
        );
        assert_eq!(
            ebi_core::scrolling::range(frame).unwrap()[0],
            (allocated * 2 - (width - 24)) as f64,
            "only the intentionally overflowing row should scroll"
        );
    }
}

#[test]
fn box_dimension_signals_accept_zero_and_keep_a_zero_sized_clip() {
    let prepared = prepare(
        r#"mut height=20pt
let pane=<Box w-100 height={height} overflow-hidden><Box width={20pt} height={20pt} fill="light1" x_align={Align.Center} y_align={Align.Center}/></Box>
Animation(children=[pane])
wait(100ms)
animate(height,to=0pt,duration=0s)
wait(100ms)"#,
    )
    .unwrap();
    let time = Fraction::new(1u64, 10u64);
    let pane = prepared.animation.find("pane").unwrap();
    assert_eq!(
        prepared
            .animation
            .sample_property(pane, Property::Height, time)
            .unwrap()
            .number()
            .unwrap()
            .value,
        0.into()
    );
    let laid = prepared
        .animation
        .layout_with(time, 200.into(), 120.into(), ebi_data::resolve_pending)
        .unwrap();
    let viewport = ebi_core::scrolling::viewport(&laid[0]).unwrap();
    assert_eq!(viewport[1], viewport[3]);
    assert!(!laid[0].geometry.children().unwrap().is_empty());
}
