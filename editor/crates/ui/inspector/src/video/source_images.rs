//! Source metadata and controls shared by native SVG and layered-image inspectors.
mod layered;
mod svg;

use std::{path::PathBuf, sync::Arc};

use shrimply_project_document::{
    project::{
        AssetSnapshot, KritaMode, LayerVisibility, ResolvedTransform, Transform, VideoItem,
        VideoItemContent,
    },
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
    entry: shrimply_visual::layered_image::LayerEntry,
    id: uuid::Uuid,
    visibility: TimelineValue<TimelineBool>,
    transform: Transform,
}

pub(crate) const LAYER_PREFIX: &str = "/content/layers/";
pub(super) const KRITA_MODE: &str = "/content/krita_mode";

enum Data {
    Svg(Vec<SvgPaintColor>),
    Layered(Vec<Layer>, Option<panko_core::Time>),
}

fn default_layer_transform(size: [u32; 2]) -> Transform {
    let center = panko::Vec2::new(size[0] as f32 * 0.5, size[1] as f32 * 0.5);
    Transform::from_resolved(ResolvedTransform {
        position: center,
        anchor: center,
        ..ResolvedTransform::IDENTITY
    })
}

enum State {
    Loading,
    Ready(AssetSnapshot, Arc<Data>),
    Failed(String),
}

type SourceKey = (PathBuf, Kind, Option<usize>);

#[derive(Default)]
pub(crate) struct Sources(AsyncAssetCache<SourceKey, Result<Arc<Data>, String>>);

impl Sources {
    pub fn poll(&mut self) -> bool {
        self.0.poll()
    }

    fn layered(&mut self, item: &VideoItem) -> Result<Arc<Data>, String> {
        if !matches!(item.content, VideoItemContent::LayeredImage(_)) {
            return Err("Item is no longer a layered image".into());
        }
        let State::Ready(snapshot, data) = self.request(item) else {
            return Err("Layered-image source metadata is not ready".into());
        };
        snapshot.verify_current()?;
        Ok(data)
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
        let key = (
            snapshot.path().to_path_buf(),
            kind,
            snapshot.bound_reader_identity(),
        );
        let loader = snapshot.clone();
        match self.0.get_or_spawn(key, snapshot.clone(), move || {
            let data = match kind {
                Kind::Svg => Data::Svg(shrimply_project_document::svg_color::paint_colors(
                    &loader.read_to_string()?,
                )),
                Kind::Layered => {
                    let (entries, duration, size) =
                        shrimply_rpc::block_on(shrimply_dependency_queue::evaluate(|| {
                            shrimply_visual::layered_image::entries(&loader)
                        }))
                        .map_err(|e| e.to_string())??;
                    Data::Layered(
                        entries
                            .into_iter()
                            .map(|entry| Layer {
                                id: uuid::Uuid::new_v4(),
                                visibility: TimelineValue::new_const(entry.visible.into()),
                                transform: default_layer_transform(size),
                                entry,
                            })
                            .collect(),
                        duration,
                    )
                }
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
        let mut cards = Vec::new();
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
                Data::Layered(layers, duration) => {
                    if duration.is_some()
                        && let VideoItemContent::LayeredImage(image) = &item.content
                    {
                        let mode = crate::present::enum_choice(
                            KRITA_MODE,
                            "Mode",
                            image.krita_mode,
                            &[
                                (KritaMode::SingleFrame, "Single Frame"),
                                (KritaMode::Video, "Video"),
                            ],
                            "krita-mode",
                        );
                        cards.push(
                            InspectorItem::new(
                                "krita",
                                "Layered Image",
                                InspectorSection {
                                    controls: vec![mode],
                                },
                            )
                            .reset_video_field(
                                KRITA_MODE,
                                serde_json::json!(KritaMode::Video),
                                "reset-krita-mode",
                            ),
                        );
                    }
                    layered::controls(item, layers, runtime)
                }
            },
        };
        cards.push(
            InspectorItem::new(key, title, InspectorSection { controls }).reset_video_field(
                reset,
                serde_json::json!([]),
                commit,
            ),
        );
        cards
    }

    pub(super) fn set_krita_mode(
        &self,
        target: &InspectorTarget,
        mode: KritaMode,
        commit: &str,
    ) -> Result<(), String> {
        self.edit_video_item(target, commit, true, |item| {
            let data = self.visual_sources.borrow_mut().layered(item)?;
            let (Data::Layered(_, Some(duration)), VideoItemContent::LayeredImage(image)) =
                (&*data, &mut item.content)
            else {
                return Err("The layered image has no animation".into());
            };
            if image.krita_mode == mode && item.source_duration == *duration {
                return Ok(false);
            }
            image.krita_mode = mode;
            item.source_duration = *duration;
            Ok(true)
        })
    }
}
