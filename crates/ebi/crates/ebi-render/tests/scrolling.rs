use ebi_core::{Fraction, Viewport};
use ebi_lang::{Engine, MemorySources};
use ebi_render::{Options, Renderer};
const SOURCE: &str = r#"bg(Color("transparent"))
let first=Box(width=120pt, height=20pt, fill=Color("blue3"), x_align=Align.Start, y_align=Align.Start)
let last=Box(width=20pt, height=20pt, position=[0pt, 80pt], fill=Color("orange3"), x_align=Align.Start, y_align=Align.Start)
let spacer=Box(width=20pt,height=3*20pt)
let clip=Box(overflow_y="auto",width=100pt,height=60pt,radius=18pt,children=[first,spacer,last])
Animation(children=[clip])
clip.scroll_to(to=[0pt, 40pt],duration=1s,ease="linear")
wait(1s)
"#;
fn animation(source: &str) -> ebi_core::Animation {
    let mut files = MemorySources::default();
    files.insert("main.ebi", format!("{}\nAnimation()", source));
    Engine::new(Viewport {
        width: 200,
        height: 120,
        dpi: 72,
        ..Default::default()
    })
    .prepare("main.ebi", &files, &Default::default())
    .unwrap()
    .animation
}
#[test]
fn scrolling_clips_pixels_and_picks_using_the_same_native_transforms() {
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(animation(SOURCE)).unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    let before = renderer.render(&scene, 0.into(), &options).unwrap();
    let after = renderer.render(&scene, 1.into(), &options).unwrap();
    let alpha =
        |frame: &ebi_render::Frame, x, y| frame.rgba[(y * frame.width as usize + x) * 4 + 3];
    assert_eq!(alpha(&before, 10, 10), 255);
    for point in [[2, 2], [110, 10]] {
        assert_eq!(alpha(&before, point[0], point[1]), 0);
        assert!(
            renderer
                .pick(&scene, 0.into(), &options, point.map(|v| v as f32), 0.)
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(alpha(&before, 10, 90), 0);
    assert_eq!(alpha(&after, 10, 10), 0);
    assert_eq!(alpha(&after, 10, 50), 255);
    assert_eq!(alpha(&after, 10, 70), 0);
    let state = renderer.frame_state(&scene, 0.into(), &options).unwrap();
    let viewport = &state.elements()[0];
    assert_eq!(viewport.layout.scroll_range[0], 0.);
    assert_eq!(
        ebi_core::verify::bounds(viewport).unwrap().max.values,
        [100., 60.]
    );
    assert_eq!(
        renderer
            .pick(&scene, 1.into(), &options, [10., 50.], 0.)
            .unwrap()
            .unwrap()
            .id,
        "last"
    );
    assert!(
        renderer
            .pick(&scene, 1.into(), &options, [10., 70.], 0.)
            .unwrap()
            .is_none()
    );
    let count = renderer.states_computed;
    assert_eq!(
        renderer.render(&scene, 0.into(), &options).unwrap().rgba,
        before.rgba
    );
    assert_eq!(renderer.states_computed, count);
}

#[test]
fn rotating_a_box_keeps_its_center_and_updates_scroll_bounds() {
    let mut renderer = Renderer::default();
    let scene = renderer
        .prepare(animation(
            r#"
let tile = Box(width=60%, height=20pt, radius=4pt, fill=Color("light1"), position_mode="absolute", position=[10pt, 38pt])
let view = Box(width=100pt, height=60pt, overflow_y="hidden", scroll=[0pt, 0pt], children=[tile])
view
tile.rotate_to(90deg, duration=1s, ease="linear")
"#,
        ))
        .unwrap();
    let options = Options::for_animation(scene.animation());
    for (time, maximum, long_axis, short_axis) in [
        (0, 0., [18., 48.], [40., 26.]),
        (1, 18., [40., 26.], [18., 48.]),
    ] {
        let time = Fraction::from(time);
        let state = renderer.frame_state(&scene, time, &options).unwrap();
        let view = &state.elements()[0];
        assert!((view.layout.scroll_range[1] - maximum).abs() < 1e-9);
        let tile = view.find("tile").unwrap();
        let bounds = ebi_core::verify::bounds(tile).unwrap();
        for (axis, center) in [40., 48.].into_iter().enumerate() {
            assert!(
                ((bounds.min.values[axis] + bounds.max.values[axis]) / 2. - center).abs() < 1e-9,
                "unexpected bounds {bounds:?} at {time}"
            );
        }
        for point in [[40., 48.], long_axis] {
            assert_eq!(
                renderer
                    .pick(&scene, time, &options, point, 0.)
                    .unwrap()
                    .unwrap()
                    .id,
                "tile"
            );
        }
        assert!(
            renderer
                .pick(&scene, time, &options, short_axis, 0.)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn offscreen_code_glyphs_do_not_prepare_native_paths() {
    let text: String = (0..100)
        .map(|index| format!("value_{index} = {index}\n"))
        .collect();
    let script = format!(
        "let view=Code(code=r\"\"\"{text}\"\"\",lang=\"python\",width=140pt,height=60pt,font_size=12pt,line_height=18pt,line_numbers=false)\nAnimation(children=[view])\nview.scroll_to(to=[0%, 100%],duration=1s,ease=\"linear\")\nwait(1s)\n"
    );
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(animation(&script)).unwrap();
    let options = Options::for_animation(scene.animation());
    renderer.record(&scene, 0.into(), &options).unwrap();
    assert!(
        renderer.geometries_prepared < 30,
        "only the visible code rows should prepare drawing paths; got {}",
        renderer.geometries_prepared
    );
    let first = renderer.geometries_prepared;
    renderer.record(&scene, 1.into(), &options).unwrap();
    assert!(
        renderer.geometries_prepared > first,
        "scrolling reveals previously deferred native glyph paths"
    );
    assert!(renderer.geometries_prepared < 60);
}

#[test]
fn percent_axis_targets_remain_relative_after_external_resize() {
    let source = "let content=Box(width=20pt,height=420pt)\nlet view=Box(overflow=\"auto\",width=100pt,height=50%,children=[content])\nAnimation(children=[view])\nview.scroll_to(y=100%,duration=1s,ease=\"linear\")\nwait(1s)";
    let mut renderer = Renderer::default();
    let axis = renderer.prepare(animation(source)).unwrap();
    let vector = renderer
        .prepare(animation(&source.replace("y=100%", "to=[0%, 100%]")))
        .unwrap();
    for height in [120, 240, 80] {
        let mut options = Options::for_animation(axis.animation());
        options.logical_height = height.into();
        let axis_state = renderer.frame_state(&axis, 1.into(), &options).unwrap();
        let vector_state = renderer.frame_state(&vector, 1.into(), &options).unwrap();
        let view = &axis_state.elements()[0];
        let offset = view.layout.scroll.unwrap();
        let maximum = ebi_core::scrolling::range(view).unwrap();
        assert_eq!(offset.values[1], maximum[1]);
        assert_eq!(offset, vector_state.elements()[0].layout.scroll.unwrap());
    }
}

#[test]
fn scroll_prefix_states_and_pictures_survive_a_suffix_reload() {
    let mut files = MemorySources::default();
    files.insert("main.ebi", format!("{}\nAnimation()", SOURCE));
    let mut engine = Engine::new(Viewport {
        width: 200,
        height: 120,
        dpi: 72,
        ..Default::default()
    });
    let before = engine
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(before.animation).unwrap();
    let options = Options::for_animation(scene.animation());
    let time = Fraction::new(1u64, 2u64);
    let picture = renderer.record(&scene, time, &options).unwrap();
    let computed = renderer.states_computed;
    files.insert("main.ebi", SOURCE.replace("wait(1s)", "wait(2s)"));
    let changed = engine
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    assert!(changed.statistics.restored_statements > 0);
    let next = renderer.prepare(changed.animation).unwrap();
    let replay = renderer.record(&next, time, &options).unwrap();
    assert_eq!(renderer.states_computed, computed);
    assert!(std::sync::Arc::ptr_eq(&picture, &replay));
}
#[test]
#[ignore = "manual scrolling benchmark"]
fn scroll_benchmark() {
    use std::{hint::black_box, time::Instant};
    let source: String = (0..1000)
        .map(|index| format!("value_{index} = {index}\n"))
        .collect();
    let code = format!(
        "let view=Code(code=r\"\"\"{source}\"\"\",lang=\"python\",width=140pt,height=60pt,font_size=12pt,line_height=18pt,line_numbers=false)\nAnimation(children=[view])\nview.scroll_to(to=[0%, 100%],duration=1s,ease=\"linear\")\nwait(1s)\n"
    );
    for (name, source) in [("shapes", SOURCE), ("1000 code rows", code.as_str())] {
        let mut renderer = Renderer::default();
        let scene = renderer.prepare(animation(source)).unwrap();
        let options = Options::for_animation(scene.animation());
        let started = Instant::now();
        for index in 0..60u64 {
            black_box(
                renderer
                    .record(&scene, Fraction::new(index, 60u64), &options)
                    .unwrap(),
            );
        }
        let cold = started.elapsed();
        let paths = renderer.geometries_prepared;
        let started = Instant::now();
        for index in (0..60u64).rev() {
            black_box(
                renderer
                    .record(&scene, Fraction::new(index, 60u64), &options)
                    .unwrap(),
            );
        }
        let warm = started.elapsed();
        assert_eq!(renderer.geometries_prepared, paths);
        eprintln!(
            "native scroll {name}, 60 frames: cold={cold:?}, cached reverse={warm:?}, paths={paths}"
        );
    }
}

#[test]
fn a_zero_height_hidden_box_clips_every_child_pixel() {
    let mut renderer = Renderer::default();
    let scene = renderer
        .prepare(animation(
            r#"bg(Color("transparent"))
let pane=<Box w-100 h-0 overflow-hidden><Box width={20pt} height={20pt} fill="blue3" x_align={Align.Center} y_align={Align.Center}/></Box>
Animation(children=[pane])
wait(1s)"#,
        ))
        .unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    let frame = renderer.render(&scene, 0.into(), &options).unwrap();
    assert!(
        frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 0)
    );
}

#[test]
fn idle_scrollbar_has_no_rail_and_its_caps_survive_a_rounded_viewport() {
    let scene=Renderer::default().prepare(animation("bg(Color(\"transparent\"))\nlet pane=<Box w-100 h-100 rounded-lg overflow-x-hidden overflow-y-scroll><Box w-100 h-500 /></Box>\nAnimation(children=[pane])\nwait(1s)")).unwrap();
    let mut renderer = Renderer::default();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    let frame = renderer.render(&scene, 0.into(), &options).unwrap();
    let coverage = |y: usize| {
        (90..100)
            .filter(|&x| frame.rgba[(y * frame.width as usize + x) * 4 + 3] > 0)
            .count()
    };
    assert_eq!(
        coverage(0),
        0,
        "the indicator must be inset from the rounded viewport corner"
    );
    assert!(
        coverage(7) > 0,
        "the leading rounded cap must remain visible"
    );
    assert!(
        coverage(15) > coverage(6),
        "the thumb must have a rounded leading cap"
    );
    assert!(
        coverage(15) <= 5,
        "idle indicator must stay thin rather than use hovered width"
    );
    assert_eq!(
        coverage(80),
        0,
        "idle overlay must not paint a permanent trough"
    );
}
