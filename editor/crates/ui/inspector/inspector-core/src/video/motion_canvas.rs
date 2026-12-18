use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use shrimply_project_document::project::{Asset, MotionCanvasItem, Time, VideoItemContent};

use crate::{
    BasicInspectorAction, InspectorItem, InspectorSection,
    model_catalog::AsyncAssetCache,
    present::{enum_choice, json_fields},
};

use super::ReloadKind;
use super::blender::PREVIEW_DOWNSAMPLES;

pub(super) const SCENE_PATH: &str = "/content/scene";

#[derive(Clone)]
pub enum MetadataState {
    Loading,
    Ready(Arc<shrimply_motion_canvas_core::Metadata>),
    Failed(String),
}

type MotionCanvasCache = AsyncAssetCache<
    (PathBuf, Option<PathBuf>),
    Result<Arc<shrimply_motion_canvas_core::Metadata>, String>,
>;

fn cache() -> &'static Mutex<MotionCanvasCache> {
    static CACHE: OnceLock<Mutex<MotionCanvasCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn resolve_scene<'a>(
    mc: &MotionCanvasItem,
    metadata: &'a shrimply_motion_canvas_core::Metadata,
) -> Option<&'a shrimply_motion_canvas_core::SceneMetadata> {
    metadata
        .scenes
        .iter()
        .find(|s| s.name == mc.scene)
        .or_else(|| metadata.scenes.first())
}

impl crate::InspectorController {
    pub(crate) fn sync_motion_canvas_metadata(
        &self,
        target: &crate::InspectorTarget,
        metadata: &shrimply_motion_canvas_core::Metadata,
    ) -> Result<(), String> {
        self.edit_video_item(target, "motion-canvas-metadata", true, |item| {
            let VideoItemContent::MotionCanvas(mc) = &mut item.content else {
                return Err("video item is not a Motion Canvas source".into());
            };
            let Some(scene) = resolve_scene(mc, metadata) else {
                return Ok(false);
            };
            let duration = Time {
                seconds: scene.duration(),
            };
            if mc.scene == scene.name && item.source_duration == duration {
                return Ok(false);
            }
            mc.scene.clone_from(&scene.name);
            item.source_duration = duration;
            Ok(true)
        })
    }
}

pub(crate) fn metadata(source: &Asset, binary: Option<&Path>) -> MetadataState {
    let snapshot = match source.snapshot() {
        Ok(s) => s,
        Err(error) => return MetadataState::Failed(error),
    };
    let (path, binary) = (snapshot.path().to_path_buf(), binary.map(Path::to_path_buf));
    match cache()
        .lock()
        .expect("Motion Canvas metadata cache poisoned")
        .get_or_spawn((path.clone(), binary.clone()), snapshot, move || {
            binary
                .as_deref()
                .ok_or_else(|| {
                    "Choose a compatible Chrome or Chromium binary in Preferences".to_string()
                })
                .and_then(|bin| shrimply_motion_canvas_core::discover(bin, &path))
                .map(Arc::new)
        }) {
        None => MetadataState::Loading,
        Some(Ok(m)) => MetadataState::Ready(m),
        Some(Err(e)) => MetadataState::Failed(e),
    }
}

pub(crate) fn poll_metadata() -> bool {
    cache()
        .lock()
        .expect("Motion Canvas metadata cache poisoned")
        .poll()
}

pub(crate) fn card(mc: &MotionCanvasItem, asset: &str, metadata: &MetadataState) -> InspectorItem {
    let mut section = InspectorSection::default();
    match metadata {
        MetadataState::Loading => loading_controls(&mut section, mc),
        MetadataState::Ready(m) => ready_controls(&mut section, mc, m),
        MetadataState::Failed(error) => {
            loading_controls(&mut section, mc);
            let scene = &mut section.controls[0];
            scene.value = "Could not load Motion Canvas".into();
            scene.values = vec![scene.value.clone()];
            scene.labels = vec![scene.value.clone()];
            scene.tooltip = error.clone();
        }
    }
    section.controls.push(enum_choice(
        "/content/preview_downsample",
        "Preview Downsampling",
        mc.preview_downsample,
        PREVIEW_DOWNSAMPLES,
        "motion-canvas-preview-downsampling",
    ));
    let default = MotionCanvasItem::default();
    InspectorItem::new("motion_canvas", "Motion Canvas", section)
        .reset_video_fields(
            json_fields!("/content", default; scene, preview_downsample),
            "reset-motion-canvas",
        )
        .actions([crate::item::HeaderAction {
            icon: "view-refresh-symbolic",
            tooltip: "Reload Motion Canvas project and scene metadata",
            sensitive: true,
            activate: BasicInspectorAction::ReloadAsset {
                asset: asset.into(),
                kind: ReloadKind::MotionCanvas,
            },
        }])
}

pub(super) fn set_field(
    item: &mut shrimply_project_document::project::VideoItem,
    path: &str,
    value: &str,
) -> Option<bool> {
    let VideoItemContent::MotionCanvas(mc) = &mut item.content else {
        return None;
    };
    if path != SCENE_PATH {
        return None;
    }
    if mc.scene == value {
        return Some(false);
    }
    mc.scene = value.to_string();
    Some(true)
}

fn loading_controls(section: &mut InspectorSection, mc: &MotionCanvasItem) {
    let value = if mc.scene.is_empty() {
        "Loading scenes…"
    } else {
        &mc.scene
    };
    section.add(
        crate::selector::selector(SCENE_PATH, "Scene", value, [(value.into(), value.into())])
            .sensitive(false)
            .immediate_commit("motion-canvas-scene"),
    );
}

fn ready_controls(
    section: &mut InspectorSection,
    mc: &MotionCanvasItem,
    metadata: &shrimply_motion_canvas_core::Metadata,
) {
    let Some(scene) = resolve_scene(mc, metadata) else {
        loading_controls(section, mc);
        section.controls[0].tooltip = "The Motion Canvas project contains no scenes".into();
        return;
    };
    section.add(
        crate::selector::selector(
            SCENE_PATH,
            "Scene",
            scene.name.clone(),
            metadata
                .scenes
                .iter()
                .map(|s| (s.name.clone(), s.name.clone())),
        )
        .sensitive(!metadata.scenes.is_empty())
        .immediate_commit("motion-canvas-scene"),
    );
}
