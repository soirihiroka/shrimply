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
            format!("mut total=0\nfor i in range(15001, start=1) {{ total={expression} }}\nAnimation()"),
        );
        let mut elapsed = Vec::new();
        for _ in 0..9 {
            let mut engine = Engine::default();
            let start = Instant::now();
            let p = engine.prepare("main.ebi", &files, &Default::default()).unwrap();
            elapsed.push(start.elapsed().as_micros());
            let expected = (1u64..=15_000).fold(0, |total, i| (total + i * 21 - 4) % 1_000_003);
            assert_eq!(
                black_box(p.bindings["total"].number().unwrap().value),
                if name == "integer" { expected.into() } else { Fraction::new(112_507_500_u64, 32_u64) },
            );
        }
        elapsed.sort_unstable();
        println!("{name} median_us={} samples={elapsed:?}", elapsed[4]);
    }
}
