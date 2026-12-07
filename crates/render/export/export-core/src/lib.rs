#[cfg(target_os = "android")]
pub mod android;
pub mod audio;
pub mod job;
pub mod media;
pub mod output;
pub mod video;
#[cfg(any(target_os = "linux", windows))]
pub mod vulkan;

use panko_media as math;
use shrimply_project_document::project::{AssetSnapshot, Project};

pub(crate) fn write_packet(
    output: &mut ffmpeg_next::format::context::Output,
    mut packet: ffmpeg_next::Packet,
    stream: usize,
    source: ffmpeg_next::Rational,
    destination: ffmpeg_next::Rational,
) -> Result<(), ffmpeg_next::Error> {
    packet.set_stream(stream);
    packet.rescale_ts(source, destination);
    packet.write_interleaved(output)
}

pub fn snapshot_assets(project: &Project) -> Result<Vec<AssetSnapshot>, String> {
    let mut assets = project
        .timeline_assets()
        .into_iter()
        .map(|asset| asset.snapshot())
        .collect::<Result<Vec<_>, _>>()?;
    if project
        .video_items()
        .any(|item| item.project_text_path().is_some())
    {
        assets.extend(
            project
                .asset_files
                .values()
                .filter_map(|asset| asset.snapshot().ok()),
        );
    }
    Ok(assets)
}

pub fn ensure_assets_current(assets: &[AssetSnapshot]) -> Result<(), String> {
    assets.iter().try_for_each(AssetSnapshot::ensure_current)
}

pub fn verify_assets_current(assets: &[AssetSnapshot]) -> Result<(), String> {
    assets.iter().try_for_each(AssetSnapshot::verify_current)
}

pub fn ensure_output_is_not_an_asset(
    project: &Project,
    output: &std::path::Path,
) -> Result<(), String> {
    let output = output
        .canonicalize()
        .or_else(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                std::path::absolute(output)
            } else {
                Err(error)
            }
        })
        .map_err(|error| {
            format!(
                "Could not resolve export path {}: {error}",
                output.display()
            )
        })?;
    if let Some(asset) = project.assets().into_iter().find(|asset| {
        asset
            .path()
            .canonicalize()
            .or_else(|_| std::path::absolute(asset.path()))
            .is_ok_and(|asset| asset == output)
    }) {
        Err(format!(
            "Export destination is also a project asset: {}",
            asset.path().display()
        ))
    } else {
        Ok(())
    }
}

pub use shrimply_project_document::{caption, project, time_format};
