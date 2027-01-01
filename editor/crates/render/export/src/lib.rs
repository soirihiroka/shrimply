#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(target_arch = "wasm32"))]
pub mod audio;
#[cfg(target_arch = "wasm32")]
#[path = "audio/formats.rs"]
pub mod audio;
pub use shrimply_interchange::captions;
#[cfg(target_arch = "wasm32")]
pub mod video {
    mod formats;
    pub use formats::*;
    pub mod settings;
}
#[cfg(target_arch = "wasm32")]
pub use {panko::quantize_gif_rgba, shrimply_aac};
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub mod desktop;
#[cfg(not(target_arch = "wasm32"))]
pub mod job;
pub mod media;
pub mod output;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub use shrimply_interchange::timeline;
#[cfg(not(target_arch = "wasm32"))]
pub mod video;

#[cfg(not(target_arch = "wasm32"))]
use ffmpeg_next::sys;
#[cfg(not(target_arch = "wasm32"))]
use panko_media as math;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::{AssetSnapshot, Project};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) unsafe fn set_extradata(
    parameters: &mut sys::AVCodecParameters,
    bytes: &[u8],
    error: &str,
) -> Result<(), String> {
    let size = i32::try_from(bytes.len()).map_err(|_| error.to_owned())?;
    let data = unsafe {
        sys::av_mallocz(bytes.len() + sys::AV_INPUT_BUFFER_PADDING_SIZE as usize).cast::<u8>()
    };
    if data.is_null() {
        return Err(error.to_owned());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
        sys::av_free(parameters.extradata.cast());
    }
    parameters.extradata = data;
    parameters.extradata_size = size;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn snapshot_assets(project: &Project) -> Result<Vec<AssetSnapshot>, String> {
    let mut assets: Vec<_> = project
        .timeline_assets()
        .into_iter()
        .map(|a| a.snapshot())
        .collect::<Result<_, _>>()?;
    if project
        .video_items()
        .any(|i| i.project_text_path().is_some())
        || project
            .audio_items()
            .any(|i| i.project_text_path().is_some())
    {
        assets.extend(
            project
                .asset_files
                .values()
                .filter_map(|a| a.snapshot().ok()),
        );
    }
    Ok(assets)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ensure_assets_current(assets: &[AssetSnapshot]) -> Result<(), String> {
    assets.iter().try_for_each(AssetSnapshot::ensure_current)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn verify_assets_current(assets: &[AssetSnapshot]) -> Result<(), String> {
    assets.iter().try_for_each(AssetSnapshot::verify_current)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ensure_output_is_not_an_asset(project: &Project, output: &Path) -> Result<(), String> {
    let resolve = |p: &Path| {
        p.canonicalize().or_else(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                std::path::absolute(p)
            } else {
                Err(e)
            }
        })
    };
    let output = resolve(output)
        .map_err(|e| format!("Could not resolve export path {}: {e}", output.display()))?;
    if let Some(asset) = project.assets().into_iter().find(|a| {
        a.path()
            .canonicalize()
            .or_else(|_| std::path::absolute(a.path()))
            .is_ok_and(|p| p == output)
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
