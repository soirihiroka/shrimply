//! Source metadata and controls shared by native SVG and layered-image inspectors.
mod layered;
mod svg;

use std::{path::PathBuf, sync::Arc};

use shrimply_project_document::{
    project::{AssetSnapshot, LayerVisibility, VideoItem, VideoItemContent},
    svg_color::SvgPaintColor,
};
use shrimply_property_model::timeline_value::{TimelineBool, TimelineValue};

use crate::{
    ControlKind, InspectorControl, InspectorController, InspectorItem, InspectorRuntime,
    InspectorSection, InspectorTarget, model_catalog::AsyncAssetCache,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Svg,
    Layered,
}

struct Layer {
    entry: shrimply_visual_core::layered_image::LayerEntry,
    default: LayerVisibility,
}

enum Data {
    Svg(Vec<SvgPaintColor>),
    Layered(Vec<Layer>),
}

enum State {
    Loading,
    Ready(AssetSnapshot, Arc<Data>),
    Failed(String),
}

#[derive(Default)]
pub(crate) struct Sources(AsyncAssetCache<(PathBuf, Kind), Result<Arc<Data>, String>>);

impl Sources {
    pub fn poll(&mut self) -> bool {
        self.0.poll()
    }

    fn request(&mut self, item: &VideoItem) -> State {
        let kind = match item.content {
            VideoItemContent::Svg => Kind::Svg,
            VideoItemContent::LayeredImage(_) => Kind::Layered,
            _ => unreachable!("source image metadata kind"),
        };
        let snapshot = match item.file.snapshot() {
            Ok(s) => s,
            Err(error) => return State::Failed(error),
        };
        let key = (snapshot.path().to_path_buf(), kind);
        let loader = snapshot.clone();
        match self.0.get_or_spawn(key, snapshot.clone(), move || {
            let data = match kind {
                Kind::Svg => Data::Svg(shrimply_project_document::svg_color::paint_colors(
                    &loader.read_to_string()?,
                )),
                Kind::Layered => Data::Layered(
                    shrimply_visual_core::layered_image::entries(loader.asset().clone())?
                        .into_iter()
                        .map(|entry| {
                            let default = LayerVisibility {
                                id: uuid::Uuid::new_v4(),
                                path: entry.path.clone(),
                                visibility: Some(TimelineValue::<TimelineBool>::new_const(
                                    entry.visible.into(),
                                )),
                            };
                            Layer { entry, default }
                        })
                        .collect(),
                ),
            };
            loader.verify_current()?;
            Ok(Arc::new(data))
        }) {
            None => State::Loading,
            Some(Ok(data)) => State::Ready(snapshot, data),
            Some(Err(error)) => State::Failed(error),
        }
    }
}

impl InspectorController {
    pub(crate) fn source_image_cards(
        &self,
        item: &VideoItem,
        runtime: InspectorRuntime,
    ) -> Vec<InspectorItem> {
        let (key, title, reset, commit) = match &item.content {
            VideoItemContent::Svg => (
                "svg-colors",
                "SVG Colors",
                "/svg_color_overrides",
                "reset-svg-colors",
            ),
            VideoItemContent::LayeredImage(_) => (
                "layered-image-layers",
                "Layers",
                "/content/layers",
                "reset-layered-image-layers",
            ),
            _ => return Vec::new(),
        };
        let controls = match self.visual_sources.borrow_mut().request(item) {
            State::Loading => vec![InspectorControl::new(
                ControlKind::InfoLoading,
                "source-image-loading",
                "Loading source metadata…",
            )],
            State::Failed(error) => {
                vec![
                    InspectorControl::new(ControlKind::ReadOnly, "source-image-error", "Status")
                        .value(error),
                ]
            }
            State::Ready(snapshot, data) => match &*data {
                Data::Svg(colors) => svg::controls(item, &snapshot, colors),
                Data::Layered(layers) => layered::controls(item, layers, runtime),
            },
        };
        vec![
            InspectorItem::new(key, title, InspectorSection { controls }).reset_video_field(
                reset,
                serde_json::json!([]),
                commit,
            ),
        ]
    }

    pub(crate) fn ensure_image_layer_control(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Result<(), String> {
        layered::ensure(self, target, control)
    }
}
