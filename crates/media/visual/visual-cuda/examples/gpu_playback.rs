fn main() -> Result<(), String> {
    use shrimply_visual_cuda::compositor::benchmark_playback;
    let mut args = std::env::args().skip(1);
    let path = std::path::PathBuf::from(args.next().ok_or("Pass a project path and frame count")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let project = shrimply_project_document::project::load_project_snapshot(&path)?;
    let count = shrimply_preview_render_core::benchmark::frame_count(
        &project,
        args.next()
            .map(|v| v.parse::<u64>().map_err(|e| e.to_string()))
            .transpose()?,
    )?;
    let report = benchmark_playback(project, count)?;
    print!("{}", report.text);
    Ok(())
}
