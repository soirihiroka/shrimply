use shrimply_project_document::project::{Time, VideoItemContent, WebAnimationItem};

use super::blender::{PREVIEW_DOWNSAMPLES, SCENE_PATH};
use crate::{
    BasicInspectorAction, ControlKind, InspectorControl, InspectorItem, InspectorSection,
    present::{enum_choice, json_fields},
};

pub type MetadataState = super::blender::MetadataState<shrimply_browser_core::Metadata>;

impl crate::InspectorController {
    pub(crate) fn sync_web_animation_metadata(
        &self,
        target: &crate::InspectorTarget,
        metadata: &shrimply_browser_core::Metadata,
    ) -> Result<(), String> {
        self.edit_video_item(target, "web-animation-metadata", true, |item| {
            let VideoItemContent::WebAnimation(mc) = &mut item.content else {
                return Err("video item is not a Web Animation source".into());
            };
            let Some((_, scene)) = metadata.scene(&mc.scene) else {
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

pub(crate) fn metadata(item: &WebAnimationItem) -> MetadataState {
    let Some(url) = &item.url else {
        return MetadataState::Failed("Enter a Web Animation plugin URL".into());
    };
    match shrimply_browser_core::metadata(url.as_str()) {
        Some(Ok(metadata)) => MetadataState::Ready(metadata),
        Some(Err(error)) => MetadataState::Failed(error),
        None => MetadataState::Loading,
    }
}

pub(crate) fn page_card(
    key: &'static str,
    title: &'static str,
    url: &str,
    mut section: InspectorSection,
) -> InspectorItem {
    section.controls.insert(
        0,
        InspectorControl::new(ControlKind::Text, "/content/url", "URL")
            .value(url)
            .immediate_commit("web-url"),
    );
    InspectorItem::new(key, title, section).actions([crate::item::HeaderAction {
        icon: "view-refresh-symbolic",
        tooltip: "Reload webpage",
        sensitive: !url.is_empty(),
        activate: BasicInspectorAction::ReloadAsset {
            asset: url.into(),
            kind: super::ReloadKind::Web,
        },
    }])
}

pub(crate) fn card(mc: &WebAnimationItem, metadata: &MetadataState) -> InspectorItem {
    let mut section = InspectorSection::default();
    match metadata {
        MetadataState::Loading => loading_controls(&mut section, mc),
        MetadataState::Ready(m) => ready_controls(&mut section, mc, m),
        MetadataState::Failed(error) => {
            loading_controls(&mut section, mc);
            let scene = &mut section.controls[0];
            scene.value = "Could not load Web Animation".into();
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
        "web-animation-preview-downsampling",
    ));
    let default = WebAnimationItem::default();
    page_card(
        "web_animation",
        "Web Animation",
        mc.url.as_ref().map_or("", |url| url.as_str()),
        section,
    )
    .reset_video_fields(
        json_fields!("/content", default; scene, preview_downsample),
        "reset-web-animation",
    )
}

pub(super) fn set_field(
    item: &mut shrimply_project_document::project::VideoItem,
    path: &str,
    value: &str,
) -> Option<bool> {
    let VideoItemContent::WebAnimation(mc) = &mut item.content else {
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

fn loading_controls(section: &mut InspectorSection, mc: &WebAnimationItem) {
    let value = if mc.scene.is_empty() {
        "Loading scenes…"
    } else {
        &mc.scene
    };
    section.add(
        crate::selector::selector(SCENE_PATH, "Scene", value, [(value.into(), value.into())])
            .sensitive(false)
            .immediate_commit("web-animation-scene"),
    );
}

fn ready_controls(
    section: &mut InspectorSection,
    mc: &WebAnimationItem,
    metadata: &shrimply_browser_core::Metadata,
) {
    let selected = metadata
        .scene(&mc.scene)
        .map_or(&mc.scene, |(_, scene)| &scene.name);
    section.add(
        crate::selector::selector(
            SCENE_PATH,
            "Scene",
            selected.clone(),
            metadata
                .scenes
                .iter()
                .map(|s| (s.name.clone(), s.name.clone())),
        )
        .immediate_commit("web-animation-scene"),
    );
}
