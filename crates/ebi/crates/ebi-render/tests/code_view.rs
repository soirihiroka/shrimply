use ebi_core::{Fraction, Viewport};
use ebi_lang::{Engine, MemorySources, Prepared};
use ebi_render::{Options, Renderer};

fn prepare(source: &str) -> Prepared {
    let mut files = MemorySources::default();
    files.insert("main.ebi", format!("{}\nAnimation()", source));
    files.insert("snippet.py", "value = 1\nreturn value\n");
    files.insert("large.txt", "word ".repeat(1200));
    Engine::new(Viewport {
        width: 360,
        height: 220,
        dpi: 72,
        ..Default::default()
    })
    .prepare("main.ebi", &files, &Default::default())
    .unwrap()
}

#[test]
fn vim_documentation_demo_renders_regex_edits_and_reopens_the_fold() {
    let source = include_str!("../../../../../docs/source/ebi/code-view.md")
        .split_once("```ebi-demo-open\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    let prepared = prepare(source);
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(prepared.animation.clone()).unwrap();
    let options = Options::for_animation(scene.animation());
    let end = prepared.animation.duration;
    renderer
        .record(&scene, end / Fraction::from(2), &options)
        .unwrap();
    renderer.record(&scene, end, &options).unwrap();
    let view = &prepared.animation.code_views["view"];
    let last = view.events.values().next_back().unwrap();
    assert!(last.to.folded.is_empty());
    assert!(last.to.document.text.contains("total:04"));
}

#[test]
fn native_code_glyph_picking_matches_rendered_coverage_and_constructor_locations() {
    let prepared = prepare(
        r#"bg(Color("transparent"))
let view=Code(src="snippet.py",font_size=22pt,line_numbers=false,rotation=17deg,position=[-30pt, 10pt])
Animation(children=[view])
wait(1s)"#,
    );
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(prepared.animation.clone()).unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    let frame = renderer.render(&scene, 0.into(), &options).unwrap();
    let states = renderer.states_computed;
    let mut glyph_samples = 0;
    for y in (0..frame.height).step_by(3) {
        for x in (0..frame.width).step_by(3) {
            let alpha = frame.rgba[((y * frame.width + x) * 4 + 3) as usize];
            if alpha > 0 && alpha < 250 {
                continue;
            }
            let hit = renderer
                .pick(
                    &scene,
                    0.into(),
                    &options,
                    [x as f32 + 0.5, y as f32 + 0.5],
                    0.,
                )
                .unwrap();
            assert_eq!(hit.is_some(), alpha > 0, "glyph coverage at {x},{y}");
            if let Some(hit) = hit {
                glyph_samples += 1;
                assert_eq!(hit.kind, "Text");
                assert!(hit.ancestors.iter().any(|id| id == "view"));
                let origin = prepared
                    .element_sources
                    .get(&hit.id)
                    .or_else(|| {
                        hit.ancestors
                            .iter()
                            .rev()
                            .find_map(|id| prepared.element_sources.get(id))
                    })
                    .expect("lazy native glyphs retain their Code constructor owner");
                assert_eq!(origin.creation.span.line, 2);
            }
        }
    }
    assert!(glyph_samples > 0);
    assert_eq!(
        renderer.states_computed, states,
        "all picks reuse the displayed frame state"
    );
}

#[test]
fn dynamic_code_style_uses_actual_color_interpolation_and_caches_reverse_frames() {
    let prepared = prepare(
        r#"bg(Color("transparent"))
let view=Code(code=r"value = 1",lang="python",font_size=22pt,line_numbers=false)
Animation(children=[view])
wait(1s)
view.style(spans=[CodeSpan(CodeRange(1,1,1,6),CodeStyle(fill=Color("orange3"),background=Color("blue5"),underline=true))],duration=1s,ease="linear")
wait(1s)"#,
    );
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(prepared.animation).unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    let initial = renderer.render(&scene, 1.into(), &options).unwrap();
    let middle = renderer
        .render(&scene, Fraction::new(3u64, 2u64), &options)
        .unwrap();
    let styled = renderer.render(&scene, 2.into(), &options).unwrap();
    assert_ne!(
        initial.rgba, middle.rgba,
        "style begins changing before the endpoint"
    );
    assert_ne!(
        middle.rgba, styled.rgba,
        "style does not jump to the endpoint"
    );
    assert_ne!(initial.rgba, styled.rgba);
    let computed = renderer.states_computed;
    let paths = renderer.geometries_prepared;
    assert_eq!(
        renderer.render(&scene, 1.into(), &options).unwrap().rgba,
        initial.rgba
    );
    assert_eq!(renderer.states_computed, computed);
    assert_eq!(renderer.geometries_prepared, paths);
}

#[test]
fn many_growing_code_views_fail_the_frame_budget_without_discarding_a_good_frame() {
    let prepared = prepare(
        r#"mut source=""
for index in range(64) {
    let view=Code(code=source,lang="plain")
    Animation(children=[view])
}
wait(1s)
animate(source,to=read<String>("large.txt"),duration=0s)
wait(1s)"#,
    );
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(prepared.animation).unwrap();
    let options = Options::for_animation(scene.animation());
    let good = renderer.record(&scene, 0.into(), &options).unwrap();
    let error = match renderer.record(&scene, 1.into(), &options) {
        Ok(_) => panic!("expanding views must stop at the generated-frame memory budget"),
        Err(error) => error,
    };
    assert!(error.contains("native frame geometry"), "{error}");
    assert!(std::sync::Arc::ptr_eq(
        &good,
        &renderer.record(&scene, 0.into(), &options).unwrap()
    ));
}
