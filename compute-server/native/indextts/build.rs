fn main() {
    println!("cargo:rerun-if-changed=fst.cpp");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file("fst.cpp")
        .compile("normalizer");
    println!("cargo:rustc-link-lib=fst");
}
