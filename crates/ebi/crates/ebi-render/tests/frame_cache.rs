use ebi_core::{Animation, Fraction, Property, TimelineDiff};
use ebi_lang::{Engine, MemorySources};
use ebi_render::{CacheLimits, Options, Renderer};
use std::{collections::BTreeMap, sync::Arc};

fn animation(source: &str) -> Animation {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        format!("bg(Color(\"transparent\"))\n{source}\nAnimation()"),
    );
    Engine::default()
        .prepare("main.ebi", &files, &BTreeMap::new())
        .unwrap()
        .animation
}
fn time(n: u64) -> Fraction {
    Fraction::new(n, 30u64)
}

#[test]
fn holds_reuse_layout_and_recording_at_distinct_exact_times() {
    let mut renderer = Renderer::default();
    let scene = renderer
        .prepare(animation(
            "let c=Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nc.fade_in(duration=1s, ease=\"linear\")\nwait(3s)",
        ))
        .unwrap();
    let options = Options::for_animation(scene.animation());
    let state = renderer
        .frame_state(&scene, Fraction::from(1), &options)
        .unwrap();
    let later = renderer
        .frame_state(&scene, Fraction::from(3), &options)
        .unwrap();
    assert!(Arc::ptr_eq(&state, &later));
    let recording = renderer
        .record(&scene, Fraction::from(1), &options)
        .unwrap();
    let later = renderer
        .record(&scene, Fraction::new(119u64, 30u64), &options)
        .unwrap();
    assert!(Arc::ptr_eq(&recording, &later));
    assert_eq!(renderer.states_computed, 1);
}

#[test]
fn lru_keeps_recently_used_frames_and_evicts_only_oldest() {
    let mut renderer = Renderer::with_cache_limits(CacheLimits {
        entries: 3,
        ..CacheLimits::default()
    });
    let scene = renderer
        .prepare(animation(
            "let c=Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nc.fade_in(duration=1s, ease=\"linear\")",
        ))
        .unwrap();
    let options = Options::for_animation(scene.animation());
    let first = renderer.frame_state(&scene, time(0), &options).unwrap();
    let old = renderer.frame_state(&scene, time(1), &options).unwrap();
    renderer.frame_state(&scene, time(2), &options).unwrap();
    assert!(Arc::ptr_eq(
        &first,
        &renderer.frame_state(&scene, time(0), &options).unwrap()
    ));
    renderer.frame_state(&scene, time(3), &options).unwrap();
    assert!(Arc::ptr_eq(
        &first,
        &renderer.frame_state(&scene, time(0), &options).unwrap()
    ));
    assert!(!Arc::ptr_eq(
        &old,
        &renderer.frame_state(&scene, time(1), &options).unwrap()
    ));
    assert_eq!(renderer.states_computed, 5);
}

#[test]
fn independently_recording_at_new_pixel_sizes_reuses_calculated_layout() {
    let mut renderer = Renderer::default();
    let scene = renderer
        .prepare(animation("Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center).fade_in(duration=1s, ease=\"linear\")"))
        .unwrap();
    let mut options = Options::for_animation(scene.animation());
    renderer.record(&scene, time(5), &options).unwrap();
    options.width /= 2;
    options.height /= 2;
    renderer.record(&scene, time(5), &options).unwrap();
    assert_eq!(renderer.states_computed, 1);
    assert_eq!(renderer.state_cache_hits, 1);
    options.logical_width /= Fraction::from(2);
    renderer.record(&scene, time(5), &options).unwrap();
    assert_eq!(renderer.states_computed, 2);
}

#[test]
fn byte_limits_and_clear_release_cache_ownership_without_invalidating_callers() {
    let mut renderer = Renderer::with_cache_limits(CacheLimits {
        state_bytes: 1,
        ..CacheLimits::default()
    });
    let scene = renderer.prepare(animation("Animation(children=[Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])")).unwrap();
    let options = Options::for_animation(scene.animation());
    let a = renderer.frame_state(&scene, time(0), &options).unwrap();
    let b = renderer.frame_state(&scene, time(0), &options).unwrap();
    assert!(!Arc::ptr_eq(&a, &b));
    let recording = renderer.record(&scene, time(0), &options).unwrap();
    renderer.clear_cache();
    assert_eq!(a.elements(), b.elements());
    assert!(!Arc::ptr_eq(
        &recording,
        &renderer.record(&scene, time(0), &options).unwrap()
    ));
}

#[test]
fn hot_edit_reuses_earlier_and_reconverged_states_but_invalidates_changed_motion() {
    let mut renderer = Renderer::default();
    let old = animation(
        "let c=Box(id=\"c\", width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[c])\nwait(1s)\nc.fade_out(duration=1s, ease=\"linear\")\nc.fade_in(duration=1s, ease=\"linear\")\nwait(1s)",
    );
    let first = renderer.prepare(old.clone()).unwrap();
    let options = Options::for_animation(first.animation());
    let early = renderer.record(&first, time(10), &options).unwrap();
    let middle = renderer.record(&first, time(45), &options).unwrap();
    let late = renderer.record(&first, time(100), &options).unwrap();
    let mut edited = old.clone();
    edited
        .tracks
        .get_mut("c")
        .unwrap()
        .get_mut(&Property::Opacity)
        .unwrap()[0]
        .easing = ebi_core::Easing::CubicOut;
    let diff = TimelineDiff::between(&old, &edited);
    assert!(!diff.affects(time(10)));
    assert!(diff.affects(time(45)));
    assert!(!diff.affects(time(60)));
    let second = renderer.prepare(edited).unwrap();
    assert!(Arc::ptr_eq(
        &early,
        &renderer.record(&second, time(10), &options).unwrap()
    ));
    assert!(!Arc::ptr_eq(
        &middle,
        &renderer.record(&second, time(45), &options).unwrap()
    ));
    assert!(Arc::ptr_eq(
        &late,
        &renderer.record(&second, time(100), &options).unwrap()
    ));
    let expected = Renderer::default()
        .render(&second, time(45), &options)
        .unwrap();
    assert_eq!(
        renderer.render(&second, time(45), &options).unwrap().rgba,
        expected.rgba
    );
}

#[test]
fn inserting_motion_into_an_old_hold_never_reuses_that_hold_at_changed_times() {
    let mut renderer = Renderer::default();
    let old = animation(
        "let c=Box(id=\"c\", width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[c])\nwait(4s)",
    );
    let first = renderer.prepare(old).unwrap();
    let options = Options::for_animation(first.animation());
    let held = renderer
        .record(&first, Fraction::from(3), &options)
        .unwrap();
    let edited = animation(
        "let c=Box(id=\"c\", width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[c])\nwait(1s)\nc.fade_out(duration=1s, ease=\"linear\")\nwait(2s)",
    );
    let second = renderer.prepare(edited).unwrap();
    let changed = renderer
        .record(&second, Fraction::from(3), &options)
        .unwrap();
    assert!(!Arc::ptr_eq(&held, &changed));
    assert_ne!(
        held.rasterize(false).unwrap().rgba,
        changed.rasterize(false).unwrap().rgba
    );
    assert!(Arc::ptr_eq(
        &held,
        &renderer.record(&second, time(10), &options).unwrap()
    ));
}

#[test]
fn reactive_background_changes_frames_without_animated_layers() {
    let source = |target| {
        animation(&format!(
            r#"
mut amount = 0
sig tint = Color("red3").mix(other=Color("blue3"), amount=amount)
bg(tint)
wait(1s)
animate(amount, to={target}, duration=1s, ease="linear")
"#,
        ))
    };
    let mut renderer = Renderer::default();
    let original = renderer.prepare(source(1)).unwrap();
    let options = Options::for_animation(original.animation());
    let initial = renderer.record(&original, time(15), &options).unwrap();
    let midway = renderer.record(&original, time(45), &options).unwrap();
    assert_ne!(
        initial.rasterize(false).unwrap().rgba,
        midway.rasterize(false).unwrap().rgba
    );

    let edited = renderer.prepare(source(0)).unwrap();
    assert!(Arc::ptr_eq(
        &initial,
        &renderer.record(&edited, time(15), &options).unwrap()
    ));
    assert_eq!(
        initial.rasterize(false).unwrap().rgba,
        renderer.render(&edited, time(45), &options).unwrap().rgba
    );
}

#[test]
fn birth_paint_order_background_and_geometry_changes_invalidate_cached_frames() {
    let base = animation(
        "Animation(children=[Box(id=\"a\", width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\nAnimation(children=[Box(id=\"b\", width=64pt, height=64pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\nwait(1s)",
    );
    let mut edits = Vec::new();
    let mut birth = base.clone();
    birth.layers[1].birth = Fraction::from(0);
    edits.push(birth);
    let mut order = base.clone();
    order.layers = order.layers.iter().rev().cloned().collect();
    edits.push(order);
    let mut background = base.clone();
    background.background = ebi_core::Color::from([Fraction::from(1); 4]);
    edits.push(background);
    let mut geometry = base.clone();
    geometry.layers[0].element.geometry = ebi_core::Geometry::Circle {
        radius: Fraction::from(100),
    }
    .into();
    edits.push(geometry);
    for edited in edits {
        let mut renderer = Renderer::default();
        let first = renderer.prepare(base.clone()).unwrap();
        let options = Options::for_animation(first.animation());
        let before = renderer
            .record(&first, Fraction::from(1), &options)
            .unwrap();
        let second = renderer.prepare(edited).unwrap();
        assert!(!Arc::ptr_eq(
            &before,
            &renderer
                .record(&second, Fraction::from(1), &options)
                .unwrap()
        ));
    }
}

#[test]
fn horizontal_ranges_expand_about_their_anchor_without_changing_vertical_extent() {
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(animation("let interval_box=Box(id=\"range\",flex_direction=\"row\",width=84pt,height=20pt,x_align=Align.Center,y_align=Align.Center,justify=Justify.SpaceBetween,children=[Box(width=4pt, height=20pt, flex_shrink=0, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center),Box(width=4pt, height=20pt, flex_shrink=0, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\ninterval_box.expand_x(origin=50%, offset=10pt, duration=1s, ease=\"linear\")")).unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.width = 128;
    options.height = 128;
    options.logical_width = Fraction::from(128);
    options.logical_height = Fraction::from(128);
    let bounds = |frame: &ebi_render::Frame| {
        let pixels: Vec<_> = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, pixel)| pixel[3] > 0)
            .map(|(index, _)| (index % frame.width as usize, index / frame.width as usize))
            .collect();
        (
            pixels.iter().map(|p| p.0).min().unwrap(),
            pixels.iter().map(|p| p.0).max().unwrap(),
            pixels.iter().map(|p| p.1).min().unwrap(),
            pixels.iter().map(|p| p.1).max().unwrap(),
        )
    };
    let empty = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    assert!(
        empty
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 0)
    );
    let half = bounds(
        &renderer
            .render(&scene, Fraction::new(1u64, 2u64), &options)
            .unwrap(),
    );
    let full = bounds(
        &renderer
            .render(&scene, Fraction::from(1), &options)
            .unwrap(),
    );
    assert_eq!((half.2, half.3), (full.2, full.3));
    assert_eq!((full.0, full.1), (22, 105));
    assert_eq!((half.0, half.1), (48, 89));
    options.width = 256;
    options.logical_width = Fraction::from(256);
    let resized = bounds(
        &renderer
            .render(&scene, Fraction::new(1u64, 2u64), &options)
            .unwrap(),
    );
    assert_eq!((resized.0, resized.1), (112, 153));
    assert_eq!((resized.2, resized.3), (full.2, full.3));
}

#[test]
fn transparent_and_opaque_exports_draw_fresh_pixels_from_shared_commands() {
    let mut renderer = Renderer::default();
    let scene = renderer
        .prepare(animation("Animation(children=[Box(opacity=0, width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\nwait(2s)\n"))
        .unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.width = 16;
    options.height = 16;
    options.encode_png = false;
    let transparent = renderer
        .render(&scene, Fraction::from(0), &options)
        .unwrap();
    let opaque = renderer
        .render_opaque(&scene, Fraction::from(0), &options)
        .unwrap();
    assert!(
        transparent
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [0, 0, 0, 0])
    );
    assert!(
        opaque
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [0, 0, 0, 255])
    );
    let hold = renderer
        .render_opaque(&scene, Fraction::from(1), &options)
        .unwrap();
    assert!(!Arc::ptr_eq(&opaque, &hold));
    assert_eq!(opaque.rgba, hold.rgba);
    assert_eq!(renderer.states_computed, 1);
    assert_eq!(renderer.cache_hits, 2);
}

#[test]
fn unused_animated_cells_and_unadded_bindings_do_not_destroy_static_frame_holds() {
    for declarations in [
        "",
        "sig fixed_scale=1\nlet decorated=Box(id=\"decorated\", scale=fixed_scale, width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[decorated])\n",
        "sig ghost_scale=unused+1\nlet ghost=Box(id=\"ghost\", scale=ghost_scale, width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\n",
    ] {
        let mut renderer = Renderer::default();
        let scene=renderer.prepare(animation(&format!("mut unused=0\n{declarations}<Animation><Animation>{{Box(id=\"still\", width=64pt, height=64pt, fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)}}</Animation>{{animate(unused,to=1,duration=10s)}}{{wait(10s)}}</Animation>"))).unwrap();
        let options = Options::for_animation(scene.animation());
        let first = renderer
            .frame_state(&scene, Fraction::from(0), &options)
            .unwrap();
        let later = renderer
            .frame_state(&scene, Fraction::from(5), &options)
            .unwrap();
        assert!(Arc::ptr_eq(&first, &later), "{declarations}");
        let record = renderer
            .record(&scene, Fraction::from(0), &options)
            .unwrap();
        let later = renderer
            .record(&scene, Fraction::from(5), &options)
            .unwrap();
        assert!(Arc::ptr_eq(&record, &later), "{declarations}");
        assert_eq!(renderer.states_computed, 1);
    }
}

#[test]
fn late_keyframe_edits_keep_prefix_state_and_recording_allocations() {
    let source = |last| {
        format!(
            "mut width=20pt\nlet shape=Box(width=width,height=20pt,fill=Color(\"blue3\"))\nshape.fade_in(duration=0s)\nanimate(width,curve=Curve(keys=[Keyframe(time=0s,value=20pt),Keyframe(time=1s,value=40pt),Keyframe(time=2s,value=60pt),Keyframe(time=3s,value=80pt),Keyframe(time=4s,value={last}pt)]))"
        )
    };
    let old = animation(&source(100));
    let new = animation(&source(120));
    let diff = TimelineDiff::between(&old, &new);
    assert!(!diff.affects(Fraction::new(3u64, 2u64)));
    assert!(diff.affects(Fraction::new(5u64, 2u64)));
    let mut renderer = Renderer::default();
    let before = renderer.prepare(old).unwrap();
    let options = Options::for_animation(before.animation());
    let early = Fraction::new(3u64, 2u64);
    let late = Fraction::new(7u64, 2u64);
    let state = renderer.frame_state(&before, early, &options).unwrap();
    let recording = renderer.record(&before, early, &options).unwrap();
    let changed = renderer.record(&before, late, &options).unwrap();
    let after = renderer.prepare(new).unwrap();
    assert!(Arc::ptr_eq(
        &state,
        &renderer.frame_state(&after, early, &options).unwrap()
    ));
    assert!(Arc::ptr_eq(
        &recording,
        &renderer.record(&after, early, &options).unwrap()
    ));
    assert!(!Arc::ptr_eq(
        &changed,
        &renderer.record(&after, late, &options).unwrap()
    ));
}

#[test]
fn repeated_direct_curve_tracks_ignore_edits_outside_their_cropped_window() {
    use ebi_core::{
        Number, Value,
        curve::{Curve, KeyInterpolation, Keyframe, Tangents},
    };
    let curve = |last: u64| {
        Arc::new(
            Curve::keyed(
                (0u64..=4)
                    .map(|i| Keyframe {
                        time: i.into(),
                        value: Value::Number(Number {
                            value: Fraction::new(if i == 4 { last } else { i }, 4u64),
                            unit: ebi_core::Unit::Number,
                        }),
                        handle_in: None,
                        handle_out: None,
                        interpolation: KeyInterpolation::Bezier,
                        tangents: Tangents::AutoClamped,
                    })
                    .collect::<Vec<_>>()
                    .into(),
            )
            .unwrap(),
        )
    };
    let mut old = animation(
        "let shape=Box(width=20pt,height=20pt,fill=Color(\"blue3\"))\nshape.fade_in(duration=0s)",
    );
    let track = &mut old
        .tracks
        .get_mut("shape")
        .unwrap()
        .get_mut(&Property::Opacity)
        .unwrap()[0];
    track.curve = Some(curve(4));
    track.start = 0.into();
    track.end = 1.into();
    track.interpolation = Some((0.into(), 4.into()));
    track.cycle = Some(ebi_core::math::cycle::Cycle::new(0.into(), 4.into()).unwrap());
    track.from = Value::Number(Number::scalar(0));
    track.to = track.sample(1.into()).unwrap();
    let mut edited = old.clone();
    let next = &mut edited
        .tracks
        .get_mut("shape")
        .unwrap()
        .get_mut(&Property::Opacity)
        .unwrap()[0];
    next.curve = Some(curve(3));
    let diff = TimelineDiff::between(&old, &edited);
    assert!(diff.invalidated.is_empty(), "{diff:?}");
    for tick in 0..80u64 {
        let time = Fraction::new(tick, 10u64);
        assert_eq!(old.sample(time).unwrap(), edited.sample(time).unwrap());
    }
}
