use ebi_core::Fraction;
use ebi_lang::{Engine, MemorySources};
use std::{hint::black_box, time::Instant};

#[test]
fn interpreter_timing() {
    for (name, expression) in [
        ("integer", "(total + i * 21 - 4) % 1_000_003"),
        ("fraction", "total + i / 32"),
    ] {
        let mut files = MemorySources::default();
        files.insert(
            "main.ebi",
            format!(
                "mut total=0\nfor i in range(15001, start=1) {{ total={expression} }}\nAnimation()"
            ),
        );
        let mut elapsed = Vec::new();
        for _ in 0..9 {
            let mut engine = Engine::default();
            let start = Instant::now();
            let p = engine
                .prepare("main.ebi", &files, &Default::default())
                .unwrap();
            elapsed.push(start.elapsed().as_micros());
            let expected = (1u64..=15_000).fold(0, |total, i| (total + i * 21 - 4) % 1_000_003);
            assert_eq!(
                black_box(p.bindings["total"].number().unwrap().value),
                if name == "integer" {
                    expected.into()
                } else {
                    Fraction::new(112_507_500_u64, 32_u64)
                },
            );
        }
        elapsed.sort_unstable();
        println!("{name} median_us={} samples={elapsed:?}", elapsed[4]);
    }
}

#[test]
fn flex_timing() {
    let mut files = MemorySources::default();
    let children = (0..1000)
        .map(|i| format!("Box(id=\"leaf_{i}\",width=1pt,height=1pt)"))
        .collect::<Vec<_>>()
        .join(",");
    files.insert(
        "main.ebi",
        format!("Animation(children=[Box(flex_direction=\"row\",width=1000pt,height=100pt,children=[{children}])])"),
    );
    let p = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let layout = || {
        p.animation
            .layout(0.into(), 1000.into(), 100.into())
            .unwrap()
    };
    let first = layout();
    let last = first[0].geometry.children().unwrap().last().unwrap();
    assert_eq!(last.position.values[0], 999.0);
    let mut elapsed = Vec::new();
    for _ in 0..9 {
        let start = Instant::now();
        for _ in 0..100 {
            black_box(layout());
        }
        elapsed.push(start.elapsed().as_micros());
    }
    elapsed.sort_unstable();
    println!("flex_100x1000 median_us={} samples={elapsed:?}", elapsed[4]);
}

#[test]
fn tiny_visual_length() {
    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        "Animation(children=[Box(width=50%,height=1pt)])",
    );
    let p = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap();
    let roots = p
        .animation
        .layout(
            0.into(),
            Fraction::new(1u64, 1_000_000_000_000_000_000u64),
            100.into(),
        )
        .unwrap();
    let width = ebi_core::math::to_f64(roots[0].layout.width.unwrap().value).unwrap();
    assert!((width - 5e-19).abs() < 5e-20, "{width}");
}

#[test]
fn seek_timing() {
    use ebi_core::reactive::{MAX_REACTIVE_NODES, Node};
    use ebi_core::{Number, Value};

    let mut files = MemorySources::default();
    files.insert(
        "main.ebi",
        "mut size=10pt\nlet box=Box(width=size,height=10pt)\nAnimation(children=[box])\nanimate(size,to=30pt,duration=2s,ease=\"linear\")",
    );
    let mut animation = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap()
        .animation;
    let frames = [60u64, 15, 23, 0, 60, 30, 0, 45];
    for target_nodes in [animation.reactive.node_count(), 30_000] {
        for i in animation.reactive.node_count()..target_nodes {
            animation
                .reactive
                .insert_node(
                    Node::Constant(Value::Number(Number::scalar(i as i64))),
                    MAX_REACTIVE_NODES,
                )
                .unwrap();
        }
        let mut elapsed = Vec::new();
        for _ in 0..9 {
            let start = Instant::now();
            for _ in 0..250 {
                for frame in frames {
                    let time = Fraction::new(frame, 30u64);
                    let elements = animation.layout(time, 640.into(), 480.into()).unwrap();
                    let width =
                        ebi_core::math::to_f64(elements[0].layout.width.unwrap().value).unwrap();
                    assert!(
                        (width - (10. + frame as f64 / 3.)).abs() < 0.000003,
                        "{time}: {width}"
                    );
                    black_box(elements);
                }
            }
            elapsed.push(start.elapsed().as_micros());
        }
        elapsed.sort_unstable();
        println!(
            "reordered_frame_layout_2000 nodes={target_nodes} median_us={} samples={elapsed:?}",
            elapsed[4]
        );
    }
}

#[test]
fn dense_seek_timing() {
    use ebi_core::reactive::{MAX_REACTIVE_NODES, Node};
    use ebi_core::{Number, Property, Unit, Value};
    const CHILDREN: usize = 600;
    let mut files = MemorySources::default();
    let children = (0..CHILDREN)
        .map(|i| format!("Box(id=\"leaf_{i}\",width=1pt,height=1pt)"))
        .collect::<Vec<_>>()
        .join(",");
    files.insert(
        "main.ebi",
        format!("Animation(children=[Box(flex_direction=\"row\",width=3000pt,height=100pt,children=[{children}])])"),
    );
    let mut animation = Engine::default()
        .prepare("main.ebi", &files, &Default::default())
        .unwrap()
        .animation;
    let graph = &mut animation.reactive;
    let length: fn(u64) -> Value = |value| {
        Value::Number(Number {
            value: value.into(),
            unit: Unit::Length,
        })
    };
    graph.set_cell(0, length(1)).unwrap();
    graph
        .animate_cell(0, 0.into(), 2.into(), length(3), ebi_core::Easing::Linear)
        .unwrap();
    let cell = graph
        .insert_node(Node::Cell(0), MAX_REACTIVE_NODES)
        .unwrap();
    for i in 0..CHILDREN {
        let offset = graph
            .insert_node(Node::Constant(length((i % 4) as u64)), MAX_REACTIVE_NODES)
            .unwrap();
        let node = graph
            .insert_node(
                Node::Binary {
                    op: "+".into(),
                    left: cell,
                    right: offset,
                },
                MAX_REACTIVE_NODES,
            )
            .unwrap();
        graph
            .bind(format!("leaf_{i}"), Property::Width, node)
            .unwrap();
    }
    let mut elapsed = Vec::new();
    for _ in 0..9 {
        let start = Instant::now();
        for _ in 0..20 {
            for frame in [60u64, 15, 23, 0, 60, 30, 0, 45] {
                let time = Fraction::new(frame, 30u64);
                let roots = animation.layout(time, 3000.into(), 100.into()).unwrap();
                let children = roots[0].geometry.children().unwrap();
                assert_eq!(children.len(), CHILDREN);
                for (index, child) in children.iter().enumerate() {
                    let width = ebi_core::math::to_f64(child.layout.width.unwrap().value).unwrap();
                    assert!(
                        (width - (1. + frame as f64 / 30. + (index % 4) as f64)).abs() < 0.000001
                    );
                }
                black_box(roots);
            }
        }
        elapsed.push(start.elapsed().as_micros());
    }
    elapsed.sort_unstable();
    println!("dense_160x600 median_us={} samples={elapsed:?}", elapsed[4]);
}
