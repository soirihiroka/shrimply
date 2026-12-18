use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use shrimply_project_document::project::{
    Asset, BlenderItem, BlenderPreviewDownsample, BlenderRenderMethod, Time, VideoItemContent,
};

use crate::{
    BasicInspectorAction, InspectorItem, InspectorSection,
    model_catalog::AsyncAssetCache,
    present::{enum_choice, json_fields},
};

use super::ReloadKind;

pub(super) const SCENE_PATH: &str = "/content/scene";
pub(super) const PREVIEW_DOWNSAMPLES: &[(BlenderPreviewDownsample, &str)] = &[
    (BlenderPreviewDownsample::Full, "Off (Full Resolution)"),
    (BlenderPreviewDownsample::X2, "2×"),
    (BlenderPreviewDownsample::X4, "4×"),
    (BlenderPreviewDownsample::X8, "8×"),
    (BlenderPreviewDownsample::X16, "16×"),
    (BlenderPreviewDownsample::X32, "32×"),
];
const VIEW_LAYER_PATH: &str = "/content/view_layer";
const CAMERA_PATH: &str = "/content/camera";

#[derive(Clone)]
pub enum MetadataState<T = shrimply_blender_core::Metadata> {
    Loading,
    Ready(Arc<T>),
    Failed(String),
}

pub(super) type BinaryMetadataCache<T> =
    AsyncAssetCache<(PathBuf, Option<PathBuf>), Result<Arc<T>, String>>;

pub(super) fn cached_metadata<T: Send + Sync + 'static>(
    cache: &Mutex<BinaryMetadataCache<T>>,
    source: &Asset,
    binary: Option<&Path>,
    missing_binary: &'static str,
    discover: fn(&Path, &Path) -> Result<T, String>,
) -> MetadataState<T> {
    let snapshot = match source.snapshot() {
        Ok(s) => s,
        Err(error) => return MetadataState::Failed(error),
    };
    let (path, binary) = (snapshot.path().to_path_buf(), binary.map(Path::to_path_buf));
    match cache
        .lock()
        .expect("External metadata cache poisoned")
        .get_or_spawn((path.clone(), binary.clone()), snapshot, move || {
            binary
                .as_deref()
                .ok_or_else(|| missing_binary.to_string())
                .and_then(|bin| discover(bin, &path))
                .map(Arc::new)
        }) {
        None => MetadataState::Loading,
        Some(Ok(m)) => MetadataState::Ready(m),
        Some(Err(e)) => MetadataState::Failed(e),
    }
}

fn cache() -> &'static Mutex<BinaryMetadataCache<shrimply_blender_core::Metadata>> {
    static CACHE: OnceLock<Mutex<BinaryMetadataCache<shrimply_blender_core::Metadata>>> =
        OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn resolve_metadata<'a>(
    blender: &BlenderItem,
    metadata: &'a shrimply_blender_core::Metadata,
) -> Option<(&'a shrimply_blender_core::SceneMetadata, String, String)> {
    let scene = metadata
        .scenes
        .iter()
        .find(|s| s.name == blender.scene)
        .or_else(|| metadata.scenes.first())?;
    let pick = |list: &[String], cur: &str, fb: &str| {
        list.iter()
            .find(|n| n.as_str() == cur)
            .cloned()
            .unwrap_or_else(|| fb.to_owned())
    };
    Some((
        scene,
        pick(
            &scene.view_layers,
            &blender.view_layer,
            &scene.active_view_layer,
        ),
        pick(&scene.cameras, &blender.camera, &scene.active_camera),
    ))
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
            let Some((scene, view_layer, camera)) = resolve_metadata(blender, metadata) else {
                return Ok(false);
            };
            let duration = Time {
                seconds: scene.duration(),
            };
            if blender.scene == scene.name
                && blender.view_layer == view_layer
                && blender.camera == camera
                && item.source_duration == duration
            {
                return Ok(false);
            }
            blender.scene.clone_from(&scene.name);
            blender.view_layer = view_layer;
            blender.camera = camera;
            item.source_duration = duration;
            Ok(true)
        })
    }
}

pub(crate) fn metadata(source: &Asset, binary: Option<&Path>) -> MetadataState {
    cached_metadata(
        cache(),
        source,
        binary,
        "Choose a compatible Blender binary in Preferences",
        shrimply_blender_core::discover,
    )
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
            scene.value = "Could not load Blender".into();
            scene.values = vec![scene.value.clone()];
            scene.labels = vec![scene.value.clone()];
            scene.tooltip = error.clone();
        }
    }
    const METHODS: &[(BlenderRenderMethod, &str)] = &[
        (BlenderRenderMethod::Solid, "Solid"),
        (BlenderRenderMethod::MaterialPreview, "Material Preview"),
        (BlenderRenderMethod::SceneRenderer, "Scene Renderer"),
    ];
    section.controls.extend([
        enum_choice(
            "/content/render_method",
            "Accurate Render Method",
            blender.render_method,
            METHODS,
            "blender-render-method",
        ),
        enum_choice(
            "/content/preview_render_method",
            "Preview Render Method",
            blender.preview_render_method,
            METHODS,
            "blender-preview-render-method",
        ),
        enum_choice(
            "/content/preview_downsample",
            "Preview Downsampling",
            blender.preview_downsample,
            PREVIEW_DOWNSAMPLES,
            "blender-preview-downsampling",
        ),
    ]);
    let default = BlenderItem::default();
    InspectorItem::new("blender", "Blender", section)
        .reset_video_fields(
            json_fields!("/content", default;
                scene, view_layer, camera, render_method, preview_render_method, preview_downsample
            ),
            "reset-blender",
        )
        .actions([crate::item::HeaderAction {
            icon: "view-refresh-symbolic",
            tooltip: "Reload Blender file and scene metadata",
            sensitive: true,
            activate: BasicInspectorAction::ReloadAsset {
                asset: asset.into(),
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
    *current = value.to_string();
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
            crate::selector::selector(path, label, value, [(value.into(), value.into())])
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
    let Some((scene, view_layer, camera)) = resolve_metadata(blender, metadata) else {
        loading_controls(section, blender);
        section.controls[0].tooltip = "The Blender file contains no scenes".into();
        return;
    };
    for (path, label, selected, options, sensitive, commit) in [
        (
            SCENE_PATH,
            "Scene",
            scene.name.clone(),
            metadata.scenes.iter().map(|s| s.name.clone()).collect(),
            true,
            "blender-scene",
        ),
        (
            VIEW_LAYER_PATH,
            "View Layer",
            view_layer,
            scene.view_layers.clone(),
            !scene.view_layers.is_empty(),
            "blender-view-layer",
        ),
        (
            CAMERA_PATH,
            "Camera",
            camera,
            scene.cameras.clone(),
            !scene.cameras.is_empty(),
            "blender-camera",
        ),
    ] {
        section.add(
            crate::selector::selector(
                path,
                label,
                selected,
                options.into_iter().map(|n| (n.clone(), n)),
            )
            .sensitive(sensitive)
            .immediate_commit(commit),
        );
    }
}
