use cxx_qt_build::CxxQtBuilder;

fn main() {
    CxxQtBuilder::new()
        .file("src/timeline_bridge.rs")
        .build()
        .export();
}
