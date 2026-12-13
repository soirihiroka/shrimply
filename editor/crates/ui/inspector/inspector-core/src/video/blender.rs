use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;
use shrimply_project_document::project::{
    Asset, BlenderItem, BlenderPreviewDownsample, BlenderRenderMethod, Time, VideoItemContent,
};

use crate::{
    BasicInspectorAction, InspectorControl, InspectorItem, InspectorSection,
    model_catalog::AsyncAssetCache,
};

use super::ReloadKind;

pub(super) const SCENE_PATH: &str = "/content/scene";
const VIEW_LAYER_PATH: &str = "/content/view_layer";
const CAMERA_PATH: &str = "/content/camera";

#[derive(Clone)]
pub enum MetadataState {
    Loading,
    Ready(Arc<shrimply_blender_core::Metadata>),
    Failed(String),
}

type BlenderCache = AsyncAssetCache<
    (PathBuf, Option<PathBuf>),
    Result<Arc<shrimply_blender_core::Metadata>, String>,
>;

fn cache() -> &'static Mutex<BlenderCache> {
    static CACHE: OnceLock<Mutex<BlenderCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

struct ResolvedMetadata<'a> {
    scene: &'a shrimply_blender_core::SceneMetadata,
    view_layer: String,
    camera: String,
}

fn resolve_metadata<'a>(
    blender: &BlenderItem,
    metadata: &'a shrimply_blender_core::Metadata,
) -> Option<ResolvedMetadata<'a>> {
    let scene = metadata
        .scenes
        .iter()
        .find(|s| s.name == blender.scene)
        .or_else(|| metadata.scenes.first())?;
    let pick = |list: &[String], current: &str, fallback: &str| {
        list.iter()
            .find(|n| n.as_str() == current)
            .cloned()
            .unwrap_or_else(|| fallback.to_owned())
    };
    Some(ResolvedMetadata {
        view_layer: pick(
            &scene.view_layers,
            &blender.view_layer,
            &scene.active_view_layer,
        ),
        camera: pick(&scene.cameras, &blender.camera, &scene.active_camera),
        scene,
    })
}

impl crate::InspectorController {
    pub(crate) fn sync_blender_metadata(
        &self,
        target: &crate::InspectorTarget,
        metadata: &shrimply_blender_core::Metadata,
    ) -> Result<(), String> {
        self.edit_video_item(target, "blender-metadata", true, |item| {
            let VideoItemContent::Blender(blender) = &mut item.content else {
                return Err("video item is not a Blender source".into());
            };
            let Some(resolved) = resolve_metadata(blender, metadata) else {
                return Ok(false);
            };
            let duration = Time {
                seconds: resolved.scene.duration(),
            };
            if blender.scene == resolved.scene.name
                && blender.view_layer == resolved.view_layer
                && blender.camera == resolved.camera
                && item.source_duration == duration
            {
                return Ok(false);
            }
            blender.scene.clone_from(&resolved.scene.name);
            blender.view_layer = resolved.view_layer;
            blender.camera = resolved.camera;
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
    let path = snapshot.path().to_path_buf();
    let binary = binary.map(Path::to_path_buf);
    let key = (path.clone(), binary.clone());
    match cache()
        .lock()
        .expect("Blender metadata cache poisoned")
        .get_or_spawn(key, snapshot, move || {
            binary
                .as_deref()
                .ok_or_else(|| "Choose a compatible Blender binary in Preferences".to_string())
                .and_then(|bin| shrimply_blender_core::discover(bin, &path))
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
        .expect("Blender metadata cache poisoned")
        .poll()
}

pub(crate) fn card(blender: &BlenderItem, asset: &str, metadata: &MetadataState) -> InspectorItem {
    let mut section = InspectorSection::default();
    match metadata {
        MetadataState::Loading => loading_controls(&mut section, blender),
        MetadataState::Ready(m) => ready_controls(&mut section, blender, m),
        MetadataState::Failed(error) => {
            loading_controls(&mut section, blender);
            let scene = &mut section.controls[0];
            scene.value = "Could not load Blender".to_string();
            scene.values = vec![scene.value.clone()];
            scene.labels = vec![scene.value.clone()];
            scene.tooltip = error.to_string();
        }
    }
    const METHODS: &[(BlenderRenderMethod, &str)] = &[
        (BlenderRenderMethod::Solid, "Solid"),
        (BlenderRenderMethod::MaterialPreview, "Material Preview"),
        (BlenderRenderMethod::SceneRenderer, "Scene Renderer"),
    ];
    section.controls.extend([
        crate::present::enum_choice(
            "/content/render_method",
            "Accurate Render Method",
            blender.render_method,
            METHODS,
            "blender-render-method",
        ),
        crate::present::enum_choice(
            "/content/preview_render_method",
            "Preview Render Method",
            blender.preview_render_method,
            METHODS,
            "blender-preview-render-method",
        ),
        crate::present::enum_choice(
            "/content/preview_downsample",
            "Preview Downsampling",
            blender.preview_downsample,
            &[
                (BlenderPreviewDownsample::Full, "Off (Full Resolution)"),
                (BlenderPreviewDownsample::X2, "2×"),
                (BlenderPreviewDownsample::X4, "4×"),
                (BlenderPreviewDownsample::X8, "8×"),
                (BlenderPreviewDownsample::X16, "16×"),
                (BlenderPreviewDownsample::X32, "32×"),
            ],
            "blender-preview-downsampling",
        ),
    ]);
    let default = BlenderItem::default();
    InspectorItem::new("blender", "Blender", section)
        .reset_video_fields(
            [
                (SCENE_PATH, Value::String(default.scene)),
                (VIEW_LAYER_PATH, Value::String(default.view_layer)),
                (CAMERA_PATH, Value::String(default.camera)),
                (
                    "/content/render_method",
                    crate::present::json(&default.render_method),
                ),
                (
                    "/content/preview_render_method",
                    crate::present::json(&default.preview_render_method),
                ),
                (
                    "/content/preview_downsample",
                    crate::present::json(&default.preview_downsample),
                ),
            ],
            "reset-blender",
        )
        .actions([crate::item::HeaderAction {
            icon: "view-refresh-symbolic",
            tooltip: "Reload Blender file and scene metadata",
            sensitive: true,
            activate: BasicInspectorAction::ReloadAsset {
                asset: asset.to_string(),
                kind: ReloadKind::Blender,
            },
        }])
}

pub(super) fn set_field(
    item: &mut shrimply_project_document::project::VideoItem,
    path: &str,
    value: &str,
) -> Option<bool> {
    let VideoItemContent::Blender(blender) = &mut item.content else {
        return None;
    };
    let current = match path {
        SCENE_PATH => &mut blender.scene,
        VIEW_LAYER_PATH => &mut blender.view_layer,
        CAMERA_PATH => &mut blender.camera,
        _ => return None,
    };
    if current == value {
        return Some(false);
    }
    current.clear();
    current.push_str(value);
    if path == SCENE_PATH {
        blender.view_layer.clear();
        blender.camera.clear();
    }
    Some(true)
}

fn loading_controls(section: &mut InspectorSection, blender: &BlenderItem) {
    for (path, label, value, placeholder, commit) in [
        (
            SCENE_PATH,
            "Scene",
            &blender.scene,
            "Loading scenes…",
            "blender-scene",
        ),
        (
            VIEW_LAYER_PATH,
            "View Layer",
            &blender.view_layer,
            "Loading view layers…",
            "blender-view-layer",
        ),
        (
            CAMERA_PATH,
            "Camera",
            &blender.camera,
            "Loading cameras…",
            "blender-camera",
        ),
    ] {
        let value = if value.is_empty() { placeholder } else { value };
        section.add(
            crate::selector::selector(path, label, value, [(value.to_string(), value.to_string())])
                .sensitive(false)
                .immediate_commit(commit),
        );
    }
}

fn ready_controls(
    section: &mut InspectorSection,
    blender: &BlenderItem,
    metadata: &shrimply_blender_core::Metadata,
) {
    let Some(resolved) = resolve_metadata(blender, metadata) else {
        loading_controls(section, blender);
        section.controls[0].tooltip = "The Blender file contains no scenes".to_string();
        return;
    };
    let make = |path,
                label,
                selected: String,
                options: Vec<String>,
                sensitive,
                commit|
     -> InspectorControl {
        crate::selector::selector(
            path,
            label,
            selected,
            options.into_iter().map(|n| (n.clone(), n)),
        )
        .sensitive(sensitive)
        .immediate_commit(commit)
    };
    section.add(make(
        SCENE_PATH,
        "Scene",
        resolved.scene.name.clone(),
        metadata.scenes.iter().map(|s| s.name.clone()).collect(),
        true,
        "blender-scene",
    ));
    section.add(make(
        VIEW_LAYER_PATH,
        "View Layer",
        resolved.view_layer,
        resolved.scene.view_layers.clone(),
        !resolved.scene.view_layers.is_empty(),
        "blender-view-layer",
    ));
    section.add(make(
        CAMERA_PATH,
        "Camera",
        resolved.camera,
        resolved.scene.cameras.clone(),
        !resolved.scene.cameras.is_empty(),
        "blender-camera",
    ));
}
