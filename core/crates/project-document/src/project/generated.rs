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
    Asciinema(Box<AsciinemaItem>),
    Pdf(Box<PdfItem>),
    Manim(Box<ManimItem>),
    // Keep shared projects readable by existing project servers.
    #[serde(rename = "sanim", alias = "ebi")]
    Ebi(Box<EbiItem>),
    Blender(Box<BlenderItem>),
    #[serde(alias = "motion_canvas")]
    WebAnimation(Box<WebAnimationItem>),
    Browser {
        url: BrowserUrl,
    },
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
    #[serde(skip_serializing_if = "SignalLinks::is_empty")]
    pub connections: SignalLinks,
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
            .field("connections", &self.connections)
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

default_struct! {
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    pub struct BlenderItem {
        pub scene: String,
        pub view_layer: String,
        pub camera: String,
        pub render_method: BlenderRenderMethod = BlenderRenderMethod::SceneRenderer,
        pub preview_render_method: BlenderRenderMethod = BlenderRenderMethod::MaterialPreview,
        pub preview_downsample: BlenderPreviewDownsample = BlenderPreviewDownsample::X2,
    }
}

snake_enum! {
    pub enum BlenderRenderMethod {
        #[serde(alias = "fast_preview", alias = "workbench")]
        Solid,
        MaterialPreview,
        #[default]
        SceneRenderer,
    }
}

snake_enum! {
    #[repr(u32)]
    pub enum BlenderPreviewDownsample {
        Full = 1,
        #[default]
        X2 = 2,
        X4 = 4,
        X8 = 8,
        X16 = 16,
        X32 = 32,
    }
}

impl BlenderPreviewDownsample {
    pub const fn factor(self) -> u32 {
        self as u32
    }
}

default_struct! {
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    pub struct WebAnimationItem {
        pub url: Option<BrowserUrl>,
        pub scene: String,
        pub preview_downsample: BlenderPreviewDownsample = BlenderPreviewDownsample::X2,
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct BrowserUrl(Box<str>);

impl TryFrom<String> for BrowserUrl {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let url = url::Url::parse(value.trim()).map_err(|_| "Enter a valid webpage URL")?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Use an HTTP or HTTPS URL without embedded credentials");
        }
        Ok(Self(url.as_str().into()))
    }
}

impl BrowserUrl {
    pub fn as_str(&self) -> &str {
        &self.0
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

snake_enum! {
    pub enum KritaMode {
        #[default]
        SingleFrame,
        Video,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LayeredImageItem {
    #[serde(default)]
    pub krita_mode: KritaMode,
    pub layers: Vec<LayerVisibility>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerVisibility {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub path: String,
    #[serde(default)]
    pub visibility: Option<TimelineValue<TimelineBool>>,
    #[serde(default)]
    pub transform: Option<Transform>,
}

timeline_struct! {
    #[serde(default)]
    pub struct ShapeItem {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl shape: ShapeKind = ShapeKind::Rect,
        tl size: panko::Vec2 = panko::Vec2::splat(300.0),
        tl star_points: u32 = 5,
        tl star_inner_radius_percent: f32 = 45.0,
        tl arrow_shaft_width_percent: f32 = 40.0,
        tl arrow_head_length_percent: f32 = 40.0,
        tl cross_arm_thickness_percent: f32 = 33.0,
        #[serde(alias = "fan_inner_radius_percent")]
        tl ellipse_inner_radius_percent: f32 = 0.0,
        tl ellipse_completion_degrees: f32 = 360.0,
        tl fill: Color<u8> = Color::<u8>::from_rgb(53, 132, 228),
        tl outline_color: Color<u8> = Color::<u8>::TRANSPARENT,
        tl outline_width: f32 = 0.0,
        tl corner_radius: f32 = 0.0,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl rounding_strategy: ShapeRoundingStrategy = ShapeRoundingStrategy::Continuous,
        tl shadow_color: Color<u8> = Color::<u8>::TRANSPARENT,
        tl shadow_distance: f32 = 0.0,
        tl shadow_direction_degrees: f32 = 90.0,
        tl shadow_width: f32 = 0.0,
        tl shadow_blur: f32 = 0.0,
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct TextItem {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl text: String = "Text".to_string(),
        #[serde(skip_serializing_if = "Vec::is_empty")]
        plain font_families: Vec<FontFamily> = Vec::new(),
        #[serde(skip_serializing_if = "Vec::is_empty")]
        plain inline_styles: Vec<shrimply_property_model::InlineStyle> = Vec::new(),
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl font_style: TextFontStyle = TextFontStyle::Normal,
        plain font_variations: Vec<FontVariation> = Vec::new(),
        tl font_weight: f32 = 400.0,
        tl tracking: f32 = 0.0,
        tl line_height: f32 = 1.0,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl h_align: TextHorizontalAlign = TextHorizontalAlign::Center,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl v_align: VerticalAlign = VerticalAlign::Middle,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl direction: TextDirection = TextDirection::Horizontal,
        tl font_size: f32 = 64.0,
        tl color: Color<u8> = Color::<u8>::WHITE,
        tl background_color: Color<u8> = Color::<u8>::TRANSPARENT,
        tl background_roundness: f32 = 0.0,
        tl background_padding: panko::Vec2 = panko::Vec2::ZERO,
        tl outline_color: Color<u8> = Color::<u8>::TRANSPARENT,
        tl outline_width: f32 = 0.0,
        tl shadow_color: Color<u8> = Color::<u8>::TRANSPARENT,
        tl shadow_distance: f32 = 0.0,
        tl shadow_direction_degrees: f32 = 90.0,
        tl shadow_width: f32 = 0.0,
        tl shadow_blur: f32 = 0.0,
    }
}

snake_enum! {
    #[derive(Hash)]
    pub enum AsciinemaTheme {
        #[default]
        Auto,
        Asciinema,
        Dracula,
        Monokai,
        Nord,
        SolarizedDark,
        SolarizedLight,
        GruvboxDark,
        GruvboxLight,
        CatppuccinMocha,
        CatppuccinLatte,
        OneDark,
        TokyoNight,
        Tango,
        #[serde(rename = "github_dark")]
        GitHubDark,
        #[serde(rename = "github_light")]
        GitHubLight,
    }
}

impl AsciinemaTheme {
    pub const ALL: &'static [Self] = &[
        Self::Auto,
        Self::Asciinema,
        Self::Dracula,
        Self::Monokai,
        Self::Nord,
        Self::SolarizedDark,
        Self::SolarizedLight,
        Self::GruvboxDark,
        Self::GruvboxLight,
        Self::CatppuccinMocha,
        Self::CatppuccinLatte,
        Self::OneDark,
        Self::TokyoNight,
        Self::Tango,
        Self::GitHubDark,
        Self::GitHubLight,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Asciinema => "asciinema",
            Self::Dracula => "dracula",
            Self::Monokai => "monokai",
            Self::Nord => "nord",
            Self::SolarizedDark => "solarized_dark",
            Self::SolarizedLight => "solarized_light",
            Self::GruvboxDark => "gruvbox_dark",
            Self::GruvboxLight => "gruvbox_light",
            Self::CatppuccinMocha => "catppuccin_mocha",
            Self::CatppuccinLatte => "catppuccin_latte",
            Self::OneDark => "one_dark",
            Self::TokyoNight => "tokyo_night",
            Self::Tango => "tango",
            Self::GitHubDark => "github_dark",
            Self::GitHubLight => "github_light",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Recording)",
            Self::Asciinema => "Asciinema",
            Self::Dracula => "Dracula",
            Self::Monokai => "Monokai",
            Self::Nord => "Nord",
            Self::SolarizedDark => "Solarized Dark",
            Self::SolarizedLight => "Solarized Light",
            Self::GruvboxDark => "Gruvbox Dark",
            Self::GruvboxLight => "Gruvbox Light",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::CatppuccinLatte => "Catppuccin Latte",
            Self::OneDark => "One Dark",
            Self::TokyoNight => "Tokyo Night",
            Self::Tango => "Tango",
            Self::GitHubDark => "GitHub Dark",
            Self::GitHubLight => "GitHub Light",
        }
    }
}

snake_enum! {
    #[derive(Hash)]
    pub enum AsciinemaCursorStyle {
        #[default]
        Block,
        Bar,
        Underline,
    }
}

impl AsciinemaCursorStyle {
    pub const ALL: &'static [Self] = &[Self::Block, Self::Bar, Self::Underline];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Bar => "bar",
            Self::Underline => "underline",
        }
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct AsciinemaItem {
        plain theme: AsciinemaTheme = AsciinemaTheme::Auto,
        plain font_families: Vec<FontFamily> = Vec::new(),
        plain cursor_style: AsciinemaCursorStyle = AsciinemaCursorStyle::Block,
        tl font_size: f32 = 16.0,
        tl line_height: f32 = 1.33,
        tl padding: f32 = 16.0,
        tl show_cursor: TimelineBool = TimelineBool::True,
        tl cursor_blink: TimelineBool = TimelineBool::True,
    }
}

impl_visit_timelines!(LayeredImageItem, fields: [layers]);
impl_visit_timelines!(LayerVisibility, ids: [id], fields: [visibility, transform]);

macro_rules! dispatch_visual_source_timelines {
    ($self:expr, $method:ident, $v:expr) => {
        match $self {
            Self::LayeredImage(x) => x.$method($v),
            Self::Asciinema(x) => x.$method($v),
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

    /// The editable transform and reset values must have independent property IDs.
    pub fn set_initial_transform(&mut self, transform: ResolvedTransform) {
        self.transform = Transform::from_resolved(transform);
        self.default_transform = Some(Transform::from_resolved(transform));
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

    pub fn web_item(
        canvas_size: CanvasSize,
        start: Time,
        end: Time,
        url: BrowserUrl,
        live: bool,
    ) -> Self {
        let content = if live {
            VisualSource::Browser { url }
        } else {
            VisualSource::WebAnimation(Box::new(WebAnimationItem {
                url: Some(url),
                ..Default::default()
            }))
        };
        Self::canvas_item(canvas_size, start, end, content)
    }

    pub fn uses_live_input(&self) -> bool {
        matches!(self.content, VisualSource::Browser { .. })
            || (self.is_live() && !self.has_recorded_live_media())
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
                | VisualSource::Asciinema(_)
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
                | VisualSource::Obj(_)
                | VisualSource::Gaussian(_)
        ) || matches!(&self.content, VisualSource::LayeredImage(image) if image.krita_mode == KritaMode::SingleFrame)
    }

    pub fn is_generated(&self) -> bool {
        matches!(
            self.content,
            VisualSource::Text(_)
                | VisualSource::Shape(_)
                | VisualSource::Paint(_)
                | VisualSource::Background(_)
                | VisualSource::Browser { .. }
        )
    }

    pub fn supports_vector_transitions(&self) -> bool {
        matches!(
            self.content,
            VisualSource::Svg | VisualSource::Text(_) | VisualSource::Shape(_)
        )
    }

    pub fn supports_playback_speed(&self) -> bool {
        !self.repeats_keyframes()
    }

    pub fn repeats_keyframes(&self) -> bool {
        self.is_generated() || self.is_static_visual_media()
    }
}
