use ebi_core::{Fraction, Geometry, Viewport};
use ebi_lang::{Engine, MemorySources};
use ebi_render::{Options, Renderer};

fn prepare(animation: &str, before: &str, patch: &str) -> (Renderer, ebi_render::Scene, Options) {
    let mut files = MemorySources::default();
    files.insert("before.txt", before);
    files.insert("change.patch", patch);
    files.insert("main.ebi", format!("let code=Code(src=\"before.txt\",lang=\"plain\",font_size=20pt,line_numbers=false)\nAnimation(children=[code])\nwait(1s)\ncode.patch(\"change.patch\",animation=\"{animation}\",duration=1s,ease=\"linear\")\nwait(1s)\n"));
    let prepared = Engine::new(Viewport {
        width: 360,
        height: 220,
        dpi: 72,
        ..Default::default()
    })
    .prepare("main.ebi", &files, &Default::default())
    .unwrap();
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(prepared.animation).unwrap();
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    (renderer, scene, options)
}

fn texts(elements: &[ebi_core::Element]) -> Vec<String> {
    fn visit(element: &ebi_core::Element, words: &mut Vec<String>) {
        if let Geometry::Text { text, .. } = element.geometry.as_ref() {
            words.push(text.to_string());
        }
        if let Some(children) = element.geometry.children() {
            for child in children {
                visit(child, words);
            }
        }
    }
    let mut words = vec![];
    for element in elements {
        visit(element, &mut words);
    }
    words
}

#[test]
fn actual_patch_modes_render_distinct_type_and_morph_but_identical_final_code() {
    let patch = "--- a/before.txt\n+++ b/before.txt\n@@ -1 +1 @@\n-alpha\n+bravo\n";
    let (mut morph, morph_scene, options) = prepare("morph", "alpha\n", patch);
    let (mut typing, typing_scene, _) = prepare("type", "alpha\n", patch);
    let during_edit = Fraction::new(5u64, 4u64);
    let morph_frame = morph.render(&morph_scene, during_edit, &options).unwrap();
    let typed_frame = typing.render(&typing_scene, during_edit, &options).unwrap();
    assert!(
        morph_frame.rgba != typed_frame.rgba,
        "type and morph must render different intermediate frames"
    );
    assert!(
        morph.render(&morph_scene, 2.into(), &options).unwrap().rgba
            == typing
                .render(&typing_scene, 2.into(), &options)
                .unwrap()
                .rgba,
        "presets must converge to identical target pixels"
    );
    let computed = typing.states_computed;
    assert_eq!(
        typing
            .render(&typing_scene, during_edit, &options)
            .unwrap()
            .rgba,
        typed_frame.rgba
    );
    assert_eq!(typing.states_computed, computed);
}

#[test]
fn actual_typewriter_patch_exposes_complete_clusters_and_exact_final_pixels() {
    let patch = "--- a/before.txt\n+++ b/before.txt\n@@ -1 +1 @@\n-x\n+e\u{301}xyz\n";
    let (mut renderer, scene, options) = prepare("type", "x\n", patch);
    // One deletion followed by four cursor clusters; two steps expose one new cluster.
    let time = Fraction::new(7u64, 5u64);
    let state = renderer.frame_state(&scene, time, &options).unwrap();
    assert_eq!(texts(state.elements()), ["e\u{301}"]);
    let final_typed = renderer.render(&scene, 2.into(), &options).unwrap();
    let (mut morph, morph_scene, _) = prepare("morph", "x\n", patch);
    assert!(
        final_typed.rgba == morph.render(&morph_scene, 2.into(), &options).unwrap().rgba,
        "typewriter must converge to exact native target pixels"
    );
    let reverse = renderer.frame_state(&scene, 0.into(), &options).unwrap();
    assert_eq!(texts(reverse.elements()), ["x"]);
}
