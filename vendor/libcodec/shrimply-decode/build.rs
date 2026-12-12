fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").unwrap() != "wasm32" {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/h264/cpu-multi");
        println!("cargo:rustc-link-search=native={}", dir.display());
        println!("cargo:rerun-if-changed={}/libfront.a", dir.display());
        println!("cargo:rustc-link-search=native={}/dav1d/src", dir.display());
        for lib in ["front", "avcodec", "avutil", "dav1d"] {
            if matches!(lib, "avcodec" | "avutil") {
                println!("cargo:rustc-link-search=native={}/lib{lib}", dir.display());
            }
            let kind = if lib == "front" {
                "static:+whole-archive"
            } else {
                "static:-bundle"
            };
            println!("cargo:rustc-link-lib={kind}={lib}");
        }
    }
}
