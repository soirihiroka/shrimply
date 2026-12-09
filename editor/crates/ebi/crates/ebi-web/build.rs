fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        // The interpreter's nested evaluation and persistent values exceed wasm-ld's 1 MiB default.
        println!("cargo:rustc-link-arg=-z");
        println!("cargo:rustc-link-arg=stack-size=16777216");
    }
}
