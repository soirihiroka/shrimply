use ebi_core::{CornerStyle, Material};
use ebi_lang::{Engine, MemorySources};

#[test]
fn material_constructors_appear_in_editor_completion() {
    use ebi_lang::editing::{CompletionScope, expression_completion};

    let source = "Box(material=Material.";
    let completion = expression_completion(
        source,
        source.len(),
        std::iter::empty(),
        false,
        CompletionScope::Script,
        None,
    )
    .unwrap();
    let names: Vec<_> = completion
        .candidates
        .iter()
        .map(|candidate| candidate.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "eggshell", "glass", "hatches", "marble", "paper", "ripple", "shader"
        ]
    );
}

#[test]
fn box_shader_runs_inline_with_sampled_inputs() {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        r#"
fn<sig> paint(ctx: ShaderContext, sig phase: Number, detail: Number): Color {
    return Rgb(ctx.u * phase, ctx.v, detail)
}
mut progress = 0
sig phase = progress
let shader = paint(phase=phase, detail=1 / 10000000000000000000)
let surface = Box(width=100pt, height=60pt, radius=12pt, corner_style="continuous",
                  material=Material.shader(shader=shader))
Animation(children=[surface])
animate(progress, to=1, duration=2s, ease="linear")
"#,
    );
    let prepared = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let animation = prepared.animation;
    let surface = animation.find("surface").unwrap();
    for (time, phase) in [(0, 0.0), (1, 0.5)] {
        let frame = animation.sample_element(surface, time.into()).unwrap();
        assert_eq!(frame.layout.corner_style, CornerStyle::Continuous);
        let Some(Material::Shader {
            source,
            inputs,
            work,
            ..
        }) = frame.layout.material.as_deref()
        else {
            panic!("expected the sampled fragment material");
        };
        assert!(*work > 0);
        assert!(source.contains("fn material(input: SurfaceInput) -> vec4f"));
        assert!(!source.contains("textureStore"));
        assert!(!source.contains("@compute"));
        assert_eq!(inputs[0][1], 1.0e-19_f32);
        assert_eq!(inputs[0][2], phase);
    }
}
