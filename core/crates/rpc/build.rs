fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = tonic_prost_build::Config::new();
    let protoc = match std::env::var_os("PROTOC") {
        Some(path) => path.into(),
        None => protoc_bin_vendored::protoc_bin_path()?,
    };
    println!("cargo:rerun-if-env-changed=PROTOC");
    println!("cargo:rerun-if-changed=proto/project.proto");
    println!("cargo:rerun-if-changed=proto/project_maintenance.proto");
    println!("cargo:rerun-if-changed=proto/editing.proto");
    println!("cargo:rerun-if-changed=proto/waveform.proto");
    config.protoc_executable(protoc);
    config.bytes([
        ".shrimply.project.v4.Chunk.data",
        ".shrimply.project.v4.LiveFrame.data",
        ".shrimply.project.v4.LiveFrame.alpha_zlib",
    ]);
    for message in ["RevisionInfo", "RevisionList", "Branch", "BranchList"] {
        config.type_attribute(
            format!(".shrimply.project.v4.{message}"),
            "#[derive(serde::Serialize)]",
        );
    }
    tonic_prost_build::configure().compile_with_config(
        config,
        &[
            "proto/project.proto",
            "proto/project_maintenance.proto",
            "proto/editing.proto",
            "proto/waveform.proto",
        ],
        &["proto"],
    )?;
    Ok(())
}
