use ebi_core::math::projection::Plot;
use ebi_lang::{Engine, MemorySources};
use ika::core_3d::asset::SceneRendererMode;
use std::collections::BTreeMap;

const SAMPLE_OBJ: &str = r#"
mtllib cube.mtl
o CubeMesh
usemtl RedMat
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
vt 0 0
vt 1 0
vt 1 1
vt 0 1
vn 0 0 1
f 1/1/1 2/2/1 3/3/1 4/4/1
"#;

const SAMPLE_MTL: &str = r#"
newmtl RedMat
Kd 0.9 0.2 0.1
Pr 0.35
Pm 0.1
"#;

const SAMPLE_MTL_UPDATED: &str = r#"
newmtl RedMat
Kd 0.1 0.8 0.2
Pr 0.2
Pm 0.0
"#;

const SAMPLE_USDA: &str = r#"#usda 1.0
(
    upAxis = "Z"
    metersPerUnit = 1.0
    timeCodesPerSecond = 30
)

def SkelRoot "Hero" {
    def Skeleton "Skel" (
        prepend apiSchemas = ["SkelBindingAPI"]
    ) {
        uniform token[] joints = ["Hips", "Hips/Spine", "Hips/Spine/Head"]
        uniform matrix4d[] bindTransforms = [
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,0,1,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,0,1.4,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,0,1.7,1) )
        ]
        uniform matrix4d[] restTransforms = [
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,0,1,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,0,0.4,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,0,0.3,1) )
        ]
        rel skel:animationSource = </Hero/Anim>
    }

    def SkelAnimation "Anim" {
        uniform token[] joints = ["Hips", "Hips/Spine", "Hips/Spine/Head"]
        float3[] translations.timeSamples = {
            0: [(0, 0, 1), (0, 0, 0.4), (0, 0, 0.3)],
            30: [(0.5, 0, 1), (0, 0, 0.4), (0, 0, 0.3)]
        }
        quatf[] rotations.timeSamples = {
            0: [(1, 0, 0, 0), (1, 0, 0, 0), (1, 0, 0, 0)],
            30: [(1, 0, 0, 0), (0.9659, 0, 0, 0.2588), (1, 0, 0, 0)]
        }
    }

    def Mesh "Body" {
        point3f[] points = [(0, 0, 0.8), (0.3, 0, 0.8), (0.15, 0, 1.8)]
        int[] faceVertexCounts = [3]
        int[] faceVertexIndices = [0, 1, 2]
        int[] primvars:skel:jointIndices = [0, 1, 2] (elementSize = 1, interpolation = "vertex")
        float[] primvars:skel:jointWeights = [1, 1, 1] (elementSize = 1, interpolation = "vertex")
    }
}
"#;

#[test]
fn obj_mtl_openusd_kinefx_physics_scene_texture_and_per_scene_renderer_toggle_work_in_ebi() {
    let mut sources = MemorySources::default();
    sources.insert("cube.obj", SAMPLE_OBJ);
    sources.insert("cube.mtl", SAMPLE_MTL);
    sources.insert("hero.usda", SAMPLE_USDA);
    sources.insert(
        "main.ebi",
        r#"
let prop = Model3D(src="cube.obj")
let hero = Model3D(src="hero.usda")

assert(len(hero.bones()) == 3)
assert(len(hero.clips()) == 1)

let rest = hero.rest_pose()
let anim = hero.sample_clip(time=0.5s, loop=true)
let blended = rest.blend(other=anim, weight=0.5)
let aimed = blended.look_at(bone="Head", target=[2pt, -2pt, 1.7pt], max_angle=45deg, weight=0.8)
let posed = aimed.morph(name="Smile", weight=0.6)

let world = PhysicsWorld3D(
    ground_z=0pt,
    ragdoll=hero,
    pose=posed,
    weight=0.3,
    root_position=[0pt, 0pt, 2pt],
    bodies=[RigidBody3D(name="crate", shape="box", size=[1pt, 1pt, 1pt], position=[2pt, 0pt, 0.5pt])]
)
let sim_a = world.sample_pose(time=0.25s, target_pose=posed, weight=0.2)
let sim_b = world.sample_pose(time=0.5s, target_pose=posed, weight=0.0, impulse_bone="Hips", impulse=[0, 5, 0], impulse_time=0.1s)
let sim_scrub = world.sample_pose(time=0.25s, target_pose=posed, weight=0.2)
assert(sim_a == sim_scrub)
let anchor = world.recovery_anchor(time=0.5s, ground_z=0pt)
assert(anchor.orientation == "face_up" or anchor.orientation == "face_down")

let ui_tex = SceneTexture(content=<Box width={120pt} height={120pt} fill="blue3" />)

let raster_scene = Scene3D(
    renderer="raster",
    children=[
        Transform3D(object=prop.pose(texture=ui_tex), translation=[2pt, 0pt, 0pt], scale=[1, 2, 1]),
        hero.pose(pose=sim_b, dual_quat=true)
    ]
)
let rt_scene = Scene3D(
    renderer="ray_tracing",
    children=[
        Cube(size=60pt, texture=ui_tex),
        hero.pose(pose=sim_a)
    ]
)
Animation(children=[Box(flex_direction="row", children=[raster_scene, rt_scene])])
wait(100ms)
"#,
    );

    let mut engine = Engine::default();
    let prepared = engine
        .prepare("main.ebi", &sources, &BTreeMap::new())
        .expect("Ebi 3D script should prepare cleanly");

    let mut modes = Vec::new();
    let mut scene_tex_counts = Vec::new();
    fn collect(el: &ebi_core::Element, modes: &mut Vec<SceneRendererMode>, st: &mut Vec<usize>) {
        if let Some(Plot::Scene(scene)) = el.layout.plot.as_deref() {
            modes.push(scene.renderer);
            st.push(scene.scene_textures().count());
        }
        if let Some(children) = el.geometry.children() {
            for c in children {
                collect(c, modes, st);
            }
        }
    }
    for layer in &prepared.animation.layers {
        collect(&layer.element, &mut modes, &mut scene_tex_counts);
    }
    assert_eq!(
        modes,
        vec![SceneRendererMode::Raster, SceneRendererMode::RayTracing]
    );
    // Both raster (Model3D with SceneTexture) and ray_tracing (Cube with SceneTexture) track SceneTexture.
    assert_eq!(scene_tex_counts, vec![1, 1]);

    fn first_model_diffuse(anim: &ebi_core::Animation) -> Option<[f32; 4]> {
        fn find(el: &ebi_core::Element) -> Option<[f32; 4]> {
            if let Some(Plot::Scene(scene)) = el.layout.plot.as_deref() {
                for m in scene.model_series() {
                    if let Some(mat) = m.instance.model.asset.materials.first() {
                        return Some([
                            mat.base_color.r,
                            mat.base_color.g,
                            mat.base_color.b,
                            mat.base_color.a,
                        ]);
                    }
                }
            }
            if let Some(children) = el.geometry.children() {
                for c in children {
                    if let Some(hit) = find(c) {
                        return Some(hit);
                    }
                }
            }
            None
        }
        anim.layers.iter().find_map(|l| find(&l.element))
    }

    let before_color = first_model_diffuse(&prepared.animation).expect("initial OBJ material");
    assert!(
        before_color[0] > 0.8 && before_color[1] < 0.3,
        "expected red MTL, got {before_color:?}"
    );

    // Verify hot-reload invalidates Model3D when sidecar `.mtl` changes!
    sources.insert("cube.mtl", SAMPLE_MTL_UPDATED);
    let reloaded = engine
        .prepare("main.ebi", &sources, &BTreeMap::new())
        .expect("reloaded Ebi 3D script after .mtl edit should prepare cleanly");
    let after_color = first_model_diffuse(&reloaded.animation).expect("reloaded OBJ material");
    assert!(
        after_color[1] > 0.7 && after_color[0] < 0.2,
        "expected green reloaded MTL after sidecar edit, got {after_color:?}"
    );
}
