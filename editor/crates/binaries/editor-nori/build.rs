use nori_input as input;
#[path = "src/app/shortcuts/overlay.rs"]
mod overlay;

fn main() {
    println!("cargo:rerun-if-changed=shortcuts");
    for (name, source) in overlay::PRESETS {
        overlay::decode(source).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}
