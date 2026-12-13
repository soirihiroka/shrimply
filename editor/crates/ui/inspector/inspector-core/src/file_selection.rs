use std::path::Path;

use crate::{InspectorControlAction, InspectorController, InspectorTarget};

#[derive(Clone, Copy, Debug)]
pub struct FileSelection {
    pub title: &'static str,
    pub extensions: &'static [&'static str],
}

impl InspectorControlAction {
    pub fn file_selection(self) -> Option<FileSelection> {
        Some(match self {
            Self::AddBinFile => FileSelection {
                title: "Add to Media Bin",
                extensions: &[],
            },
            Self::SelectVideoGenerationMedia { .. } => FileSelection {
                title: "Select generation media",
                extensions: &[
                    "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "mp4", "mov", "mkv",
                    "webm", "wav", "mp3", "flac", "ogg", "opus", "m4a", "aac",
                ],
            },
            Self::SelectObject3dModel { .. } => FileSelection {
                title: "Select 3D model",
                extensions: &["obj", "glb"],
            },
            Self::SelectScene3dEnvironment => FileSelection {
                title: "Select environment image",
                extensions: ika::image::codecs::RASTER_EXTENSIONS,
            },
            Self::SelectPaintTexture { .. } => FileSelection {
                title: "Select paint texture",
                extensions: ika::image::codecs::RASTER_EXTENSIONS,
            },
            _ => return None,
        })
    }
}
