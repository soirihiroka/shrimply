use hashbrown::HashMap;
use serde::{Deserialize, Serialize};
use std::{any::Any, fmt, sync::Arc};
use uuid::Uuid;

use super::{
    CanvasSize, Color, ResolvedTransform, SequenceReference, Time, Transform, VerticalAlign,
    VisualItem,
};
use shrimply_3dgs_core::GaussianScene;
use shrimply_paint_model::PaintItem;
use shrimply_property_model::timeline_value::*;
pub use shrimply_property_model::{
    DEFAULT_TEXT_FONT_FAMILY, FontFamily, FontVariation, ShapeKind, ShapeRoundingStrategy,
    TextDirection, TextFontStyle, TextHorizontalAlign,
};
use shrimply_scene_3d::ObjScene;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum VisualSource {
    #[default]
    Media,
    Image,
    Gif,
    AnimatedImage,
    Svg,
    Pdf(Box<PdfItem>),
    Manim(Box<ManimItem>),
    // Keep shared projects readable by existing project servers.
    #[serde(rename = "sanim", alias = "ebi")]
    Ebi(Box<EbiItem>),
    Blender(Box<BlenderItem>),
    #[serde(alias = "psd")]
    LayeredImage(Box<LayeredImageItem>),
    Text(Box<TextItem>),
    Shape(Box<ShapeItem>),
    Paint(Box<PaintItem>),
    Background(Box<shrimply_background::Background>),
    Obj(Box<ObjScene>),
    Gaussian(Box<GaussianScene>),
    FoldedSequence(SequenceReference),
    Live(Box<super::LiveClip>),
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PdfItem {
    pub page: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ManimItem {
    pub scene: String,
    pub parameters: HashMap<String, ManimParameterValue>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EbiItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_file: Option<String>,
    pub parameters: std::collections::BTreeMap<String, serde_json::Value>,
    /// The immutable scene already validated by the Ebi command.
    #[serde(skip)]
    prepared_export: Option<Arc<dyn Any + Send + Sync>>,
}

impl fmt::Debug for EbiItem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EbiItem")
            .field("project_file", &self.project_file)
            .field("parameters", &self.parameters)
            .field("has_prepared_export", &self.prepared_export.is_some())
            .finish()
    }
}

impl EbiItem {
    pub fn with_prepared_export(mut self, prepared: Arc<dyn Any + Send + Sync>) -> Self {
        self.prepared_export = Some(prepared);
        self
    }

    pub fn prepared_export<T: Any + Send + Sync>(&self) -> Result<Option<Arc<T>>, String> {
        self.prepared_export
            .clone()
            .map(|p| {
                p.downcast::<T>()
                    .map_err(|_| "Invalid prepared Ebi scene".into())
            })
            .transpose()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlenderItem {
    pub scene: String,
    pub view_layer: String,
    pub camera: String,
    pub render_method: BlenderRenderMethod,
    pub preview_render_method: BlenderRenderMethod,
    pub preview_downsample: BlenderPreviewDownsample,
}

impl Default for BlenderItem {
    fn default() -> Self {
        Self {
            scene: String::new(),
            view_layer: String::new(),
            camera: String::new(),
            render_method: BlenderRenderMethod::SceneRenderer,
            preview_render_method: BlenderRenderMethod::MaterialPreview,
            preview_downsample: BlenderPreviewDownsample::X2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlenderRenderMethod {
    #[serde(alias = "fast_preview", alias = "workbench")]
    Solid,
    MaterialPreview,
    #[default]
    SceneRenderer,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlenderPreviewDownsample {
    Full,
    #[default]
    X2,
    X4,
    X8,
    X16,
    X32,
}

impl BlenderPreviewDownsample {
    pub const fn factor(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::X2 => 2,
            Self::X4 => 4,
            Self::X8 => 8,
            Self::X16 => 16,
            Self::X32 => 32,
        }
    }
}

pub const MANIM_ANTI_ALIASING_KEY: &str = "shrimply-anti-aliasing";

pub use shrimply_property_model::{DynamicControl, DynamicValue as ManimParameterValue};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManimParameter {
    pub key: String,
    pub label: String,
    pub default: ManimParameterValue,
    pub value: ManimParameterValue,
    pub control: DynamicControl,
}

impl ManimParameter {
    pub fn validate(&self, value: ManimParameterValue) -> Result<ManimParameterValue, String> {
        self.control.validate(value).ok_or_else(|| {
            format!(
                "value for Manim parameter {:?} does not match its reflected control",
                self.key
            )
        })
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LayeredImageItem {
    pub layers: Vec<LayerVisibility>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerVisibility {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub path: String,
    #[serde(default)]
    pub visibility: Option<TimelineValue<TimelineBool>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ShapeItem {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub shape: TimelineValue<ShapeKind>,
    pub size: TimelineValue<panko::Vec2>,
    pub star_points: TimelineValue<u32>,
    pub star_inner_radius_percent: TimelineValue<f32>,
    pub arrow_shaft_width_percent: TimelineValue<f32>,
    pub arrow_head_length_percent: TimelineValue<f32>,
    pub cross_arm_thickness_percent: TimelineValue<f32>,
    #[serde(alias = "fan_inner_radius_percent")]
    pub ellipse_inner_radius_percent: TimelineValue<f32>,
    pub ellipse_completion_degrees: TimelineValue<f32>,
    pub fill: TimelineValue<Color<u8>>,
    pub outline_color: TimelineValue<Color<u8>>,
    pub outline_width: TimelineValue<f32>,
    pub corner_radius: TimelineValue<f32>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub rounding_strategy: TimelineValue<ShapeRoundingStrategy>,
    pub shadow_color: TimelineValue<Color<u8>>,
    pub shadow_distance: TimelineValue<f32>,
    pub shadow_direction_degrees: TimelineValue<f32>,
    pub shadow_width: TimelineValue<f32>,
    pub shadow_blur: TimelineValue<f32>,
}

impl Default for ShapeItem {
    fn default() -> Self {
        Self {
            shape: TimelineValue::new_const(ShapeKind::Rect),
            size: TimelineValue::new_const(panko::Vec2::splat(300.0)),
            star_points: TimelineValue::new_const(5),
            star_inner_radius_percent: TimelineValue::new_const(45.0),
            arrow_shaft_width_percent: TimelineValue::new_const(40.0),
            arrow_head_length_percent: TimelineValue::new_const(40.0),
            cross_arm_thickness_percent: TimelineValue::new_const(33.0),
            ellipse_inner_radius_percent: TimelineValue::default(),
            ellipse_completion_degrees: TimelineValue::new_const(360.0),
            fill: TimelineValue::new_const(Color::<u8>::from_rgb(53, 132, 228)),
            outline_color: TimelineValue::default(),
            outline_width: TimelineValue::default(),
            corner_radius: TimelineValue::default(),
            rounding_strategy: TimelineValue::new_const(ShapeRoundingStrategy::Continuous),
            shadow_color: TimelineValue::default(),
            shadow_distance: TimelineValue::default(),
            shadow_direction_degrees: TimelineValue::new_const(90.0),
            shadow_width: TimelineValue::default(),
            shadow_blur: TimelineValue::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TextItem {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub text: TimelineValue<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub font_families: Vec<FontFamily>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub font_style: TimelineValue<TextFontStyle>,
    pub font_variations: Vec<FontVariation>,
    pub font_weight: TimelineValue<f32>,
    pub tracking: TimelineValue<f32>,
    pub line_height: TimelineValue<f32>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub h_align: TimelineValue<TextHorizontalAlign>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub v_align: TimelineValue<VerticalAlign>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub direction: TimelineValue<TextDirection>,
    pub font_size: TimelineValue<f32>,
    pub color: TimelineValue<Color<u8>>,
    pub background_color: TimelineValue<Color<u8>>,
    pub background_roundness: TimelineValue<f32>,
    pub background_padding: TimelineValue<panko::Vec2>,
    pub outline_color: TimelineValue<Color<u8>>,
    pub outline_width: TimelineValue<f32>,
    pub shadow_color: TimelineValue<Color<u8>>,
    pub shadow_distance: TimelineValue<f32>,
    pub shadow_direction_degrees: TimelineValue<f32>,
    pub shadow_width: TimelineValue<f32>,
    pub shadow_blur: TimelineValue<f32>,
}

impl Default for TextItem {
    fn default() -> Self {
        Self {
            text: TimelineValue::new_const("Text".to_string()),
            font_families: Vec::new(),
            font_style: TimelineValue::new_const(TextFontStyle::Normal),
            font_variations: Vec::new(),
            font_weight: TimelineValue::new_const(400.0),
            tracking: TimelineValue::default(),
            line_height: TimelineValue::new_const(1.0),
            h_align: TimelineValue::new_const(TextHorizontalAlign::Center),
            v_align: TimelineValue::new_const(VerticalAlign::Middle),
            direction: TimelineValue::new_const(TextDirection::Horizontal),
            font_size: TimelineValue::new_const(64.0),
            color: TimelineValue::new_const(Color::<u8>::WHITE),
            background_color: TimelineValue::default(),
            background_roundness: TimelineValue::default(),
            background_padding: TimelineValue::default(),
            outline_color: TimelineValue::default(),
            outline_width: TimelineValue::default(),
            shadow_color: TimelineValue::default(),
            shadow_distance: TimelineValue::default(),
            shadow_direction_degrees: TimelineValue::new_const(90.0),
            shadow_width: TimelineValue::default(),
            shadow_blur: TimelineValue::default(),
        }
    }
}

impl_visit_timelines!(LayeredImageItem, fields: [layers]);
impl_visit_timelines!(LayerVisibility, ids: [id], fields: [visibility]);
impl_visit_timelines!(
    ShapeItem,
    fields: [
        shape, rounding_strategy, size, star_points, star_inner_radius_percent,
        arrow_shaft_width_percent, arrow_head_length_percent, cross_arm_thickness_percent,
        ellipse_inner_radius_percent, ellipse_completion_degrees, fill, outline_color,
        outline_width, corner_radius, shadow_color, shadow_distance, shadow_direction_degrees,
        shadow_width, shadow_blur
    ]
);
impl_visit_timelines!(
    TextItem,
    fields: [
        text, font_style, h_align, v_align, direction, font_size, font_weight, tracking,
        line_height, color, background_color, background_roundness, background_padding,
        outline_width, outline_color, shadow_color, shadow_distance, shadow_direction_degrees,
        shadow_width, shadow_blur
    ]
);

macro_rules! dispatch_visual_source_timelines {
    ($self:expr, $method:ident, $v:expr) => {
        match $self {
            Self::LayeredImage(x) => x.$method($v),
            Self::Text(x) => x.$method($v),
            Self::Shape(x) => x.$method($v),
            Self::Paint(x) => x.$method($v),
            Self::Background(x) => x.$method($v),
            Self::Obj(x) => x.$method($v),
            Self::Gaussian(x) => x.$method($v),
            Self::Live(x) => x.$method($v),
            _ => {}
        }
    };
}

impl VisitTimelines for VisualSource {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        dispatch_visual_source_timelines!(self, visit_timelines, v);
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        dispatch_visual_source_timelines!(self, visit_timelines_mut, v);
    }
}

impl VisualItem {
    fn with_content(start: Time, end: Time, transform: Transform, content: VisualSource) -> Self {
        Self {
            start,
            end,
            transform,
            content,
            ..Self::default()
        }
    }

    pub(super) fn canvas_item(
        canvas_size: CanvasSize,
        start: Time,
        end: Time,
        content: VisualSource,
    ) -> Self {
        Self {
            source_width: canvas_size.width.max(1),
            source_height: canvas_size.height.max(1),
            ..Self::with_content(start, end, Transform::fill(canvas_size), content)
        }
    }

    fn centered_transform(canvas_size: CanvasSize, anchor: panko::Vec2) -> Transform {
        Transform::from_resolved(ResolvedTransform {
            position: panko::Vec2::new(
                canvas_size.width.max(1) as f32 * 0.5,
                canvas_size.height.max(1) as f32 * 0.5,
            ),
            anchor,
            ..ResolvedTransform::IDENTITY
        })
    }

    pub fn video_generation_item(canvas_size: CanvasSize, start: Time, end: Time) -> Self {
        Self {
            video_generation: Some(Box::default()),
            ..Self::canvas_item(canvas_size, start, end, VisualSource::Media)
        }
    }

    pub fn paint_item(canvas_size: CanvasSize, start: Time, end: Time) -> Self {
        Self::canvas_item(
            canvas_size,
            start,
            end,
            VisualSource::Paint(Box::new(PaintItem::new(canvas_size))),
        )
    }

    pub fn background_item(canvas_size: CanvasSize, start: Time, end: Time) -> Self {
        Self::canvas_item(
            canvas_size,
            start,
            end,
            VisualSource::Background(Box::default()),
        )
    }

    pub fn obj_scene_item(canvas_size: CanvasSize, start: Time, end: Time) -> Self {
        Self::with_content(
            start,
            end,
            Self::centered_transform(canvas_size, panko::Vec2::splat(150.0)),
            VisualSource::Obj(Box::default()),
        )
    }

    pub fn text_item(canvas_size: CanvasSize, start: Time, end: Time) -> Self {
        Self::with_content(
            start,
            end,
            Self::centered_transform(canvas_size, panko::Vec2::ZERO),
            VisualSource::Text(Box::new(TextItem {
                font_families: vec![FontFamily::GoogleFonts {
                    name: DEFAULT_TEXT_FONT_FAMILY.to_string(),
                }],
                outline_color: TimelineValue::new_const(Color::<u8>::BLACK),
                shadow_color: TimelineValue::new_const(Color::<u8>::BLACK),
                ..TextItem::default()
            })),
        )
    }

    pub fn shape_item(canvas_size: CanvasSize, start: Time, end: Time) -> Self {
        Self::with_content(
            start,
            end,
            Self::centered_transform(canvas_size, panko::Vec2::splat(150.0)),
            VisualSource::Shape(Box::new(ShapeItem {
                outline_color: TimelineValue::new_const(Color::<u8>::BLACK),
                shadow_color: TimelineValue::new_const(Color::<u8>::BLACK),
                ..ShapeItem::default()
            })),
        )
    }

    pub fn is_media(&self) -> bool {
        matches!(
            self.content,
            VisualSource::Media
                | VisualSource::Image
                | VisualSource::Gif
                | VisualSource::AnimatedImage
                | VisualSource::Svg
                | VisualSource::Pdf(_)
                | VisualSource::Blender(_)
                | VisualSource::LayeredImage(_)
                | VisualSource::Obj(_)
                | VisualSource::Gaussian(_)
        ) || self.has_recorded_live_media()
    }

    pub fn uses_file_asset(&self) -> bool {
        self.is_media()
            || matches!(self.content, VisualSource::Manim(_))
            || matches!(self.content, VisualSource::Ebi(_)) && self.project_text_path().is_none()
    }

    pub fn source_path(&self) -> &std::path::Path {
        self.project_text_path()
            .map(std::path::Path::new)
            .unwrap_or_else(|| self.file.path())
    }

    pub fn project_text_path(&self) -> Option<&str> {
        match &self.content {
            VisualSource::Ebi(settings) => settings.project_file.as_deref(),
            _ => None,
        }
    }

    pub fn is_video_media(&self) -> bool {
        matches!(self.content, VisualSource::Media) || self.has_recorded_live_media()
    }

    pub fn is_static_visual_media(&self) -> bool {
        matches!(
            self.content,
            VisualSource::Image
                | VisualSource::Svg
                | VisualSource::Pdf(_)
                | VisualSource::LayeredImage(_)
                | VisualSource::Obj(_)
                | VisualSource::Gaussian(_)
        )
    }

    pub fn is_generated(&self) -> bool {
        matches!(
            self.content,
            VisualSource::Text(_)
                | VisualSource::Shape(_)
                | VisualSource::Paint(_)
                | VisualSource::Background(_)
        )
    }

    pub fn supports_vector_transitions(&self) -> bool {
        matches!(
            self.content,
            VisualSource::Svg | VisualSource::Text(_) | VisualSource::Shape(_)
        )
    }

    pub fn repeats_keyframes(&self) -> bool {
        self.is_generated() || self.is_static_visual_media()
    }
}
