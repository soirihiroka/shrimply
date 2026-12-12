fn main() {
    let mut args = std::env::args().skip(1);
    let bytes = std::fs::read(args.next().unwrap()).unwrap();
    let options = args.map(|s| s.parse().unwrap()).collect();
    let report = pollster::block_on(shrimply_decode::run(bytes, options));
    assert!(report.starts_with("verified"), "{report}");
    print!("{report}");
}
