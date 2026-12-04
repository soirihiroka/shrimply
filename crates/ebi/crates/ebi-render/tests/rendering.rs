#[path = "../../../../ika/crates/ika-fonts/tests/support/fixture.rs"]
mod font_fixture;
use ebi_core::Fraction;
use ebi_lang::{Engine, MemorySources};
use ebi_render::{Options, Renderer, Scene};
use std::collections::BTreeMap;

fn scene(source: &str) -> Scene {
    scene_in(source, 1920, 1080)
}
fn scene_in(source: &str, width: u32, height: u32) -> Scene {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        format!("bg(Color(\"transparent\"))\n{source}\nAnimation()"),
    );
    Scene::new(
        Engine::new(ebi_core::Viewport {
            width,
            height,
            dpi: 72,
            ..ebi_core::Viewport::default()
        })
        .prepare("main.ebi", &files, &BTreeMap::new())
        .unwrap()
        .animation,
    )
    .unwrap()
}
#[test]
fn renders_actual_circle_pixels_and_png() {
    assert_eq!(
        ebi_core::Animation::default().background,
        ebi_core::Color::parse("window_bg_dark").unwrap()
    );
    let scene = scene_in(
        "Animation(children=[Box(fill=Color(\"red\"), width=2*(10pt), height=2*(10pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\n",
        64,
        64,
    );
    let frame = Renderer::default()
        .render(
            &scene,
            Fraction::from(0),
            &Options::for_animation(scene.animation()),
        )
        .unwrap();
    assert_eq!(&frame.png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(
        &frame.rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4],
        &[255, 0, 0, 255]
    );
    assert_eq!(frame.rgba[3], 0);
}

#[test]
fn box_material_draws_an_ebi_gpu_function_under_group_opacity() {
    let scene = scene_in(
        r#"
fn<sig> surface(ctx: ShaderContext, sig green: Number): Color {
    return Rgb(ctx.u, green, ctx.dpi / 72)
}
let tile = Box(width=32pt, height=32pt, material=Material.shader(shader=surface(green=0.25)))
Animation(children=[Box(width=32pt, height=32pt, radius=10pt, corner_style="continuous",
    fill=Color("red"), opacity=0.5, x_align=Align.Center, y_align=Align.Center,
    material=Material.glass(blur=0pt, refraction=0pt, tint=Color("black")),
    children=[tile])])
"#,
        64,
        64,
    );
    let frame = Renderer::default()
        .render(
            &scene,
            Fraction::from(0),
            &Options::for_animation(scene.animation()),
        )
        .unwrap();
    let [r, g, b, a] = frame.rgba.as_chunks::<4>().0[32 * 64 + 32];
    assert!(
        (126..=134).contains(&r),
        "red channel should come from the surface UV"
    );
    assert!(
        (62..=66).contains(&g),
        "green channel should come from a bound GPU argument"
    );
    assert!(
        b >= 254 && a.abs_diff(128) <= 1,
        "viewport DPI and group opacity: {b}, {a}"
    );
}

#[test]
fn glass_blurs_underlying_art_and_applies_an_adwaita_tint() {
    let scene = scene_in(
        r#"
mut strength = 0%
sig glass = Material.glass(blur=3pt, refraction=8pt, tint=Color("blue1").alpha(strength))
<Box w-full h-full flex-row>
    <Box flex-1 h-full fill="dark4"/>
    <Box flex-1 h-full fill="orange1"/>
</Box>
<Box w-64 h-40 rounded-12 x_align={Align.Center} y_align={Align.Center} material={glass}/>
animate(strength, to=35%, duration=1s, ease="linear")
"#,
        128,
        64,
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let clear = renderer.render(&scene, 0.into(), &options).unwrap();
    let tinted = renderer.render(&scene, 1.into(), &options).unwrap();
    let [clear, tinted] = [&clear, &tinted].map(|frame| frame.rgba.as_chunks::<4>().0);
    let at = |x: usize| 32 * 128 + x;
    assert_eq!(clear[at(20)], tinted[at(20)]);
    let weight = |offset: i32| (-0.5 * (offset as f32 / 3.).powi(2)).exp();
    let sum = (-9..=9).map(weight).sum::<f32>();
    let dark = f32::from(clear[at(20)][0]);
    let light = f32::from(clear[at(110)][0]);
    for x in [58, 61, 63, 66] {
        let fraction = ((64 - x as i32).max(-9)..=9).map(weight).sum::<f32>() / sum;
        let expected = (dark + (light - dark) * fraction).round() as u8;
        assert!(clear[at(x)][0].abs_diff(expected) <= 2, "Gaussian at x={x}");
    }
    assert!(tinted[at(48)][2] > clear[at(48)][2] + 30);
}

#[test]
fn paper_material_renders_tint_grain_and_scale() {
    let scene = scene_in(
        r#"
mut grain = 0
mut scale = 1
sig paper = Material.paper(color=Color("brown3"), grain=grain, scale=scale)
Animation(children=[Box(width=48pt, height=48pt, radius=8pt, material=paper,
    x_align=Align.Center, y_align=Align.Center)])
animate(grain, to=1, duration=1s, ease="linear")
animate(scale, to=2, duration=1s, ease="linear")
"#,
        64,
        64,
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let flat = renderer.render(&scene, 0.into(), &options).unwrap();
    let textured = renderer.render(&scene, 1.into(), &options).unwrap();
    let rescaled = renderer.render(&scene, 2.into(), &options).unwrap();
    let [flat, textured, rescaled] =
        [&flat, &textured, &rescaled].map(|frame| frame.rgba.as_chunks::<4>().0);
    let inside = || (20..44).flat_map(|y| (20..44).map(move |x| y * 64 + x));
    assert!(inside().all(|i| flat[i] == [152, 106, 68, 255]));
    assert!(inside().any(|i| textured[i][0].abs_diff(flat[i][0]) > 2));
    assert!(inside().any(|i| rescaled[i][0].abs_diff(textured[i][0]) > 2));
    assert_eq!(textured[0][3], 0);
}

#[test]
fn hatches_material_renders_ink_with_gaps_and_rotates() {
    let scene = scene_in(
        r#"
mut angle = 0deg
sig ink = Material.hatches(color=Color("dark5"), density=20, angle=angle,
    width=1pt, crosshatch=true, length=20pt, roughness=0.7)
Animation(children=[Box(width=48pt, height=48pt, material=ink,
    x_align=Align.Center, y_align=Align.Center)])
animate(angle, to=35deg, duration=1s, ease="linear")
"#,
        64,
        64,
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let initial = renderer.render(&scene, 0.into(), &options).unwrap();
    let rotated = renderer.render(&scene, 1.into(), &options).unwrap();
    let pixels = initial.rgba.as_chunks::<4>().0;
    let inside = || (20..44).flat_map(|y| (20..44).map(move |x| y * 64 + x));
    assert!(inside().any(|i| pixels[i][3] > 128));
    assert!(inside().any(|i| pixels[i][3] < 16));
    assert_ne!(initial.rgba, rotated.rgba);
}

#[test]
fn paper_and_hatches_follow_box_translation_and_rotation() {
    let scene = scene_in(
        r#"
let paper = Material.paper(grain=1)
let ink = Material.hatches(color=Color("black"), density=38, crosshatch=true)
<Animation>
    <Box w-32 h-32 position={[-32pt, -32pt]} material={paper} x_align={Align.Center} y_align={Align.Center}/>
    <Box w-32 h-32 position={[32pt, -32pt]} rotation={90deg} material={paper} x_align={Align.Center} y_align={Align.Center}/>
    <Box w-32 h-32 position={[-32pt, 32pt]} material={ink} x_align={Align.Center} y_align={Align.Center}/>
    <Box w-32 h-32 position={[32pt, 32pt]} rotation={90deg} material={ink} x_align={Align.Center} y_align={Align.Center}/>
</Animation>
"#,
        128,
        128,
    );
    let frame = Renderer::default()
        .render(
            &scene,
            Fraction::from(0),
            &Options::for_animation(scene.animation()),
        )
        .unwrap();
    let pixels = frame.rgba.as_chunks::<4>().0;
    for row in [0, 64] {
        for y in 22..42 {
            for x in 22..42 {
                let original = pixels[(y + row) * 128 + x];
                let transformed = pixels[(x + row) * 128 + 127 - y];
                assert!(
                    original
                        .into_iter()
                        .zip(transformed)
                        .all(|(a, b)| a.abs_diff(b) <= 2),
                    "texture moved relative to the box at ({x}, {y}) in row {row}"
                );
            }
        }
    }
}

#[test]
fn output_resizing_preserves_relative_position() {
    let scene = scene_in(
        "Animation(children=[Box(fill=Color(\"blue\"), position=[-25%, 0%], width=2*(5pt), height=2*(5pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\n",
        64,
        64,
    );
    let mut options = Options::for_animation(scene.animation());
    options.width = 128;
    options.height = 128;
    let frame = Renderer::default()
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    assert_eq!(
        &frame.rgba[(64 * 128 + 32) * 4..(64 * 128 + 32) * 4 + 4],
        &[0, 0, 255, 255]
    );
}
#[test]
fn same_frame_reuses_cache() {
    let scene = scene(
        "Animation(children=[Box(width=64pt, height=64pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\n",
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let first = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let second = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    assert_eq!(renderer.cache_hits, 1);
}

#[test]
fn render_work_limits_apply_to_compositing() {
    let scene = scene_in(
        "Animation(children=[Box(children= [Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)], opacity= 0.5)])\n",
        64,
        64,
    );
    let mut options = Options::for_animation(scene.animation());
    options.max_work = 10;
    assert!(
        Renderer::default()
            .render(&scene, Fraction::from(0), &options)
            .unwrap_err()
            .contains("work budget")
    );
}
#[test]
fn cached_frames_respect_changed_work_limits() {
    let scene = scene_in(
        "Animation(children=[Box(children= [Box(width=2*(2pt), height=2*(2pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)], opacity= 0.5)])\n",
        16,
        16,
    );
    let mut options = Options::for_animation(scene.animation());
    let mut renderer = Renderer::default();
    renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    options.max_work = 1;
    assert!(
        renderer
            .render(&scene, Fraction::from(0), &options)
            .is_err()
    );
}
#[test]
fn box_opacity_applies_after_overlapping_descendants_composite() {
    let scene = scene_in(
        "let a = Box(position_mode=\"absolute\",width=16pt, height=16pt, fill=Color(\"red\"), x_align=Align.Center, y_align=Align.Center)\nlet b = Box(position_mode=\"absolute\",width=16pt, height=16pt, fill=Color(\"blue\"), x_align=Align.Center, y_align=Align.Center)\nlet overlay=Box(width=16pt, height=16pt, fill=Color(\"transparent\"), children=[a,b], x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[Box(children=[overlay],width=16pt,height=16pt,opacity=0.5)])\n",
        16,
        16,
    );
    let frame = Renderer::default()
        .render(
            &scene,
            Fraction::from(0),
            &Options::for_animation(scene.animation()),
        )
        .unwrap();
    let pixel = &frame.rgba[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4];
    assert_eq!(pixel[0], 0);
    assert_eq!(pixel[2], 255);
    assert!((127..=128).contains(&pixel[3]));
}
#[test]
fn pixel_budget_rejects_large_surfaces() {
    let scene = scene(
        "Animation(children=[Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\n",
    );
    let mut options = Options::for_animation(scene.animation());
    options.max_pixels = 1;
    assert!(
        Renderer::default()
            .render(&scene, Fraction::from(0), &options)
            .unwrap_err()
            .contains("limit")
    );
}
#[test]
fn later_motion_frame_changes_pixels() {
    let scene = scene_in(
        "let marker = Box(position=[-25%, 0%], width=2*(4pt), height=2*(4pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nmarker.move_to([25%, 0%], duration=1s, ease=\"linear\")\n",
        64,
        64,
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let first = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let later = renderer
        .render(&scene, Fraction::from(1), &options)
        .unwrap();
    assert_ne!(first.rgba, later.rgba);
}

#[test]
fn recording_clips_overflow_to_the_webgpu_attachment() {
    let scene = scene_in(
        "Animation(children=[Box(width=100pt, height=100pt, fill=Color(\"red\"), x_align=Align.Center, y_align=Align.Center)])",
        16,
        16,
    );
    let frame = Renderer::default()
        .render(
            &scene,
            Fraction::from(0),
            &Options::for_animation(scene.animation()),
        )
        .unwrap();
    assert_eq!((frame.width, frame.height), (16, 16));
    assert_eq!(frame.rgba.len(), 16 * 16 * 4);
    assert!(
        frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [255, 0, 0, 255])
    );
}

#[test]
fn portable_shaped_outlines_render_without_retaining_font_objects() {
    let mut files = MemorySources::default();
    files.insert("font.ttf", font_fixture::bytes());
    files.insert("main.ebi","bg(Color(\"transparent\"))\nlet font=Font(\"font.ttf\")\nlet label=Text(\"AV ffi السلام\",font=font,font_size=24pt,fill=Color(\"white\"))\nlabel.write(duration=1s, ease=\"linear\")\nAnimation()");
    let prepared = Engine::new(ebi_core::Viewport {
        width: 240,
        height: 96,
        dpi: 72,
        ..ebi_core::Viewport::default()
    })
    .prepare("main.ebi", &files, &BTreeMap::new())
    .unwrap();
    let ebi_core::Geometry::Text { outline, .. } =
        prepared.animation.layers[0].element.geometry.as_ref()
    else {
        panic!("text geometry")
    };
    assert!(!outline.is_empty());
    let scene = Scene::new(prepared.animation).unwrap();
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let start = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let trace = renderer
        .render(&scene, Fraction::new(1u64, 4u64), &options)
        .unwrap();
    let frame = renderer
        .render(&scene, Fraction::from(1), &options)
        .unwrap();
    assert!(start.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
    assert!(trace.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    assert!(frame.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    assert_ne!(trace.rgba, frame.rgba);
}

#[test]
fn create_draws_a_line_segment_instead_of_fading_the_whole_line() {
    let scene = scene_in(
        "let line=Line(end=[40pt, 0pt],width=4pt,fill=Color(\"red\"))\nline.create(duration=1s, ease=\"linear\")",
        64,
        64,
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let start = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    assert!(start.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
    let middle = renderer
        .render(&scene, Fraction::new(1u64, 2u64), &options)
        .unwrap();
    assert_eq!(
        &middle.rgba[(32 * 64 + 16) * 4..(32 * 64 + 16) * 4 + 4],
        &[255, 0, 0, 255]
    );
    assert_eq!(middle.rgba[(32 * 64 + 48) * 4 + 3], 0);
    let end = renderer
        .render(&scene, Fraction::from(1), &options)
        .unwrap();
    assert_eq!(end.rgba[(32 * 64 + 48) * 4 + 3], 255);
}

#[test]
fn write_traces_then_fills_and_inverse_returns_to_empty() {
    let mut renderer = Renderer::default();
    for (forward, reverse) in [("create", "uncreate"), ("write", "unwrite")] {
        let scene = scene_in(
            &format!(
                "let shape=Box(width=32pt, height=32pt, fill=Color(\"red\"), x_align=Align.Center, y_align=Align.Center)\nshape.{forward}(duration=1s,ease=\"linear\")\nshape.{reverse}(duration=1s,ease=\"linear\")"
            ),
            64,
            64,
        );
        let options = Options::for_animation(scene.animation());
        let frame =
            |renderer: &mut Renderer, time| renderer.render(&scene, time, &options).unwrap();
        let first = frame(&mut renderer, Fraction::from(0));
        let quarter = frame(&mut renderer, Fraction::new(1u64, 4u64));
        assert!(quarter.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        assert!(
            quarter.rgba.as_chunks::<4>().0.iter().any(|p| p[3] >= 127),
            "a reveal must expose solid pixels, not fade everything"
        );
        if forward == "write" {
            assert_eq!(
                quarter.rgba[(32 * 64 + 32) * 4 + 3],
                0,
                "Write leaves the interior empty during its tracing phase"
            );
            let filling = frame(&mut renderer, Fraction::new(3u64, 4u64));
            assert!((127..=128).contains(&filling.rgba[(32 * 64 + 32) * 4 + 3]));
        }
        let whole = frame(&mut renderer, Fraction::from(1));
        assert_eq!(
            &whole.rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4],
            &[255, 0, 0, 255]
        );
        assert_eq!(
            quarter.rgba,
            frame(&mut renderer, Fraction::new(7u64, 4u64)).rgba
        );
        assert_eq!(first.rgba, frame(&mut renderer, Fraction::from(2)).rgba);
    }
}

#[test]
fn group_write_reveals_children_without_changing_their_layout() {
    let scene = scene_in(
        "let group=Box(flex_direction=\"row\",children=[Box(width=16pt, height=16pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center),Box(width=2*(8pt), height=2*(8pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)],gap=8pt)\ngroup.write(duration=1s, ease=\"linear\")",
        64,
        64,
    );
    let options = Options::for_animation(scene.animation());
    let mut renderer = Renderer::default();
    let start = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let middle = renderer
        .render(&scene, Fraction::new(1u64, 4u64), &options)
        .unwrap();
    let end = renderer
        .render(&scene, Fraction::from(1), &options)
        .unwrap();
    assert!(start.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
    assert!(middle.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    assert!(
        end.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0)
            .count()
            > middle
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 0)
                .count()
    );
}

#[test]
fn grow_and_shrink_render_centered_without_zero_scale_artifacts() {
    let scene = scene_in(
        "let shape=Box(width=32pt, height=32pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nshape.grow_from_center(duration=1s, ease=\"linear\")\nshape.shrink_to_center(duration=1s, ease=\"linear\")",
        64,
        64,
    );
    let options = Options::for_animation(scene.animation());
    let mut renderer = Renderer::default();
    let start = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let middle = renderer
        .render(&scene, Fraction::new(1u64, 2u64), &options)
        .unwrap();
    let end = renderer
        .render(&scene, Fraction::from(2), &options)
        .unwrap();
    assert!(start.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
    assert_eq!(middle.rgba[(32 * 64 + 32) * 4 + 3], 255);
    assert_eq!(middle.rgba[(32 * 64 + 20) * 4 + 3], 0);
    assert_eq!(start.rgba, end.rgba);
}

#[test]
fn style_timing_and_viewport_hot_edits_reuse_paths_but_geometry_edits_do_not() {
    let original = scene_in(
        "Animation(children=[Box(width=32pt, height=24pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])",
        64,
        64,
    );
    let mut renderer = Renderer::default();
    let animation = original.animation().clone();
    let first = renderer.prepare(animation.clone()).unwrap();
    assert_eq!(renderer.geometry_cache_hits, 0);
    let mut edited = animation.clone();
    edited.width = 128;
    edited.layers[0].element.fill = ebi_core::Color::from([
        Fraction::from(1),
        Fraction::from(0),
        Fraction::from(0),
        Fraction::from(1),
    ])
    .into();
    edited.duration = Fraction::from(2);
    let second = renderer.prepare(edited).unwrap();
    assert_eq!(renderer.geometry_cache_hits, 0);
    assert_eq!(renderer.geometries_prepared, 0);
    let a = renderer
        .render(
            &first,
            Fraction::from(0),
            &Options::for_animation(first.animation()),
        )
        .unwrap();
    let b = renderer
        .render(
            &second,
            Fraction::from(0),
            &Options::for_animation(second.animation()),
        )
        .unwrap();
    assert_ne!(a.rgba, b.rgba);
    assert_eq!(renderer.geometries_prepared, 1);
    assert_eq!(renderer.geometry_cache_hits, 1);
    let mut geometry_edit = animation;
    geometry_edit.layers[0]
        .element
        .set(
            ebi_core::Property::Width,
            ebi_core::Value::Number(ebi_core::Number {
                value: Fraction::from(16),
                unit: ebi_core::Unit::Length,
            }),
        )
        .unwrap();
    let changed = renderer.prepare(geometry_edit).unwrap();
    assert_eq!(renderer.geometries_prepared, 1);
    renderer
        .record(
            &changed,
            0.into(),
            &Options::for_animation(changed.animation()),
        )
        .unwrap();
    assert_eq!(renderer.geometries_prepared, 2);
    assert_eq!(renderer.geometry_cache_hits, 1);
    renderer.clear_cache();
    renderer.prepare(first.animation().clone()).unwrap();
    assert_eq!(renderer.geometry_cache_hits, 1);
}

#[test]
fn full_geometry_validation_rejects_nonfinite_path_measurements() {
    let mut animation = scene_in("Animation(children=[Line(end=[1pt, 1pt])])", 64, 64)
        .animation()
        .clone();
    animation.layers[0].element.geometry = ebi_core::Geometry::Line {
        end: ebi_core::Vec2 {
            values: [3e38, 3e38],
            unit: ebi_core::Unit::Length,
        },
        width: Fraction::from(1),
    }
    .into();
    let scene = Scene::new(animation).unwrap();
    let error = Renderer::default().validate_geometry(&scene).unwrap_err();
    assert!(error.contains("path contour length"), "{error}");
}

#[test]
fn overlapping_trace_and_fill_preserve_element_opacity() {
    for kind in ["create", "write"] {
        let scene = scene_in(
            &format!(
                "let shape=Box(width=32pt, height=32pt, opacity=0.5, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nshape.{kind}(duration=1s,ease=\"linear\")"
            ),
            64,
            64,
        );
        let frame = Renderer::default()
            .render(
                &scene,
                Fraction::new(3u64, 4u64),
                &Options::for_animation(scene.animation()),
            )
            .unwrap();
        let max = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .max()
            .unwrap();
        assert!(
            max <= 128,
            "{kind}: trace and fill accumulated opacity to {max}"
        );
        assert!(max > 0);
    }
}

#[test]
fn retained_dimension_samples_draw_their_current_paths_and_allow_reverse_seeks() {
    let scene = scene_in(
        "mut extent=10pt\nsig breadth=extent\nAnimation(children=[Box(id=\"box\", width=breadth, height=10pt, fill=Color(\"red\"), x_align=Align.Center, y_align=Align.Center)])\n<Animation absolute flow=\"sequence\">{animate(extent,to=20pt,duration=2s)}</Animation>\nwait(2s)",
        64,
        64,
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let expanded = renderer
        .render(&scene, Fraction::from(2), &options)
        .unwrap();
    let original = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let pixel = (32 * 64 + 40) * 4;
    assert_eq!(&expanded.rgba[pixel..pixel + 4], &[255, 0, 0, 255]);
    assert_eq!(original.rgba[pixel + 3], 0);
    let repeated = renderer
        .render(&scene, Fraction::from(2), &options)
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(&expanded, &repeated));
}

#[test]
fn animated_rectangle_corner_radius_changes_real_corner_pixels_and_reverse_seeks() {
    let scene = scene_in(
        "mut corner=0pt\nsig rounding=corner\nAnimation(children=[Box(id=\"box\", width=20pt, height=20pt, radius=rounding, fill=Color(\"red\"), x_align=Align.Center, y_align=Align.Center)])\n<Animation absolute flow=\"sequence\">{animate(corner,to=10pt,duration=2s)}</Animation>\nwait(2s)",
        64,
        64,
    );
    let mut renderer = Renderer::default();
    let options = Options::for_animation(scene.animation());
    let rounded = renderer
        .render(&scene, Fraction::from(2), &options)
        .unwrap();
    let sharp = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let corner = (23 * 64 + 23) * 4;
    let center = (32 * 64 + 32) * 4;
    assert_eq!(&sharp.rgba[corner..corner + 4], &[255, 0, 0, 255]);
    assert_eq!(rounded.rgba[corner + 3], 0);
    assert_eq!(&rounded.rgba[center..center + 4], &[255, 0, 0, 255]);
    assert!(std::sync::Arc::ptr_eq(
        &rounded,
        &renderer
            .render(&scene, Fraction::from(2), &options)
            .unwrap()
    ));
}
