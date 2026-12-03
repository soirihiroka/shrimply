use ebi_core::{ListLength, Type, Unit};
use ebi_lang::{Engine, MemorySources};

fn prepare(source: &str) -> Result<ebi_lang::Prepared, ebi_core::Diagnostic> {
    let mut sources = MemorySources::default();
    sources.insert("main.ebi", source);
    Engine::default().prepare("main.ebi", &sources, &Default::default())
}

#[test]
fn geometric_curves_are_typed_and_sampled_by_distance() {
    let prepared = prepare(
        r#"
let route:Curve<List<Number,2>>=Curve(points=[[0,0],[2,0],[10,0]],interpolation="linear")
let middle=route.at(0.5)
assert(middle==[5,0])
let tangent=route.direction(0.5)
assert(tangent==[1,0])
Animation()
"#,
    )
    .unwrap();
    assert_eq!(
        prepared.bindings["middle"].ty(),
        Type::List(Box::new(Type::Numeric(Unit::Number)), ListLength::Exact(2))
    );
    assert!(prepare("let route=Curve(points=[[0,0],[1,1,1]])\nAnimation()").is_err());
    assert!(
        prepare("let route=Curve(points=[[0,0],[1,1]],constant_speed=true)\nAnimation()").is_err()
    );
}
