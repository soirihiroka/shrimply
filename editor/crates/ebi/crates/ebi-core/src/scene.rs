use crate::{Color, Value, Vec2, math, timeline_diff};
use fraction::Fraction;
use imbl::{OrdMap, OrdSet, Vector};
use num_traits::Zero;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(crate) fn flow_position_error(id: &str, reactive: &crate::reactive::ReactiveGraph) -> String {
    if reactive.binding(id, Property::PositionMode).is_some() {
        format!(
            "flow layout controls '{id}.position' because its position_mode signal may become relative; use a constant absolute position_mode for manual position animation, or animate the containing Box or its layout properties instead"
        )
    } else {
        format!(
            "flow layout controls '{id}.position'; animate the containing Box or change its layout properties instead"
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Geometry {
    Media {
        asset: Arc<crate::media::Asset>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<Arc<crate::media::SvgPart>>,
        width: Fraction,
        height: Fraction,
        #[serde(default)]
        fit: crate::media::Fit,
    },
    Circle {
        radius: Fraction,
    },
    Line {
        end: Vec2,
        width: Fraction,
    },
    Polygon {
        points: Arc<Vec<Vec2>>,
    },
    /// A single open, stroked path; dense plots do not create one element per segment.
    Polyline {
        points: Arc<Vec<Vec2>>,
        width: Fraction,
    },
    Outline {
        outline: Arc<Vec<TextSegment>>,
        bounds: crate::verify::Bounds,
    },
    Text {
        text: Arc<str>,
        font: crate::Font,
        size: Fraction,
        outline: Arc<Vec<TextSegment>>,
        bounds: crate::verify::Bounds,
        /// A sampled text/font/size changed and requires native shaping before layout.
        pending: bool,
        #[serde(skip)]
        edit: Option<Arc<crate::text::EditFrame>>,
    },
    Box {
        #[serde(default)]
        children: Vector<Element>,
        #[serde(default)]
        radius: CornerRadius,
    },
    Code {
        document: Arc<crate::code::Document>,
        options: Arc<crate::code::view::Options>,
        children: Vector<Element>,
        #[serde(default)]
        pending: bool,
        #[serde(default)]
        source_changed: bool,
        #[serde(default)]
        presentation: Option<crate::code::view::Presentation>,
    },
    Path {
        start: Vec2,
        segments: Arc<Vec<math::path::Segment>>,
        closed: bool,
        bounds: crate::verify::Bounds,
        width: Option<Fraction>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CornerRadius {
    Fixed(Fraction),
    Pill,
}
impl Default for CornerRadius {
    fn default() -> Self {
        Self::Fixed(0.into())
    }
}
impl From<Fraction> for CornerRadius {
    fn from(radius: Fraction) -> Self {
        Self::Fixed(radius)
    }
}
impl CornerRadius {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        if let Value::String(text) = value {
            return if text.as_ref() == "full" {
                Ok(Self::Pill)
            } else {
                Err("radius accepts a Length or \"full\"".into())
            };
        }
        checked_number(
            value,
            crate::Unit::Length,
            Some(0.into()),
            None,
            "radius requires a finite nonnegative Length",
        )
        .map(Self::Fixed)
    }
    pub fn is_zero(&self) -> bool {
        matches!(self, Self::Fixed(r) if r.is_zero())
    }
    pub fn resolve(&self, width: Fraction, height: Fraction) -> Fraction {
        match self {
            Self::Fixed(r) => *r,
            Self::Pill => width.min(height) / Fraction::from(2),
        }
    }
}

impl Geometry {
    pub fn stroke_width(&self) -> Option<Fraction> {
        match self {
            Self::Line { width, .. } | Self::Polyline { width, .. } => Some(*width),
            Self::Path { width, .. } => *width,
            _ => None,
        }
    }
    pub fn children(&self) -> Option<&Vector<Element>> {
        match self {
            Self::Box { children, .. } | Self::Code { children, .. } => Some(children),
            _ => None,
        }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vector<Element>> {
        match self {
            Self::Box { children, .. } | Self::Code { children, .. } => Some(children),
            _ => None,
        }
    }
}

pub use ika::fonts::TextSegment;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub id: String,
    pub geometry: Arc<Geometry>,
    pub position: Vec2,
    pub rotation: Fraction,
    pub scale: Fraction,
    pub opacity: Fraction,
    pub fill: crate::Paint,
    #[serde(default)]
    pub stroke: Option<crate::paint::Stroke>,
    #[serde(default)]
    pub reveal: Reveal,
    #[serde(default)]
    pub horizontal: HorizontalTransform,
    pub layout: Layout,
}

/// Horizontal drawing transform; layout dimensions remain stable while a range expands.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HorizontalTransform {
    pub scale: Fraction,
    pub origin: crate::Number,
    pub offset: Fraction,
}
impl Default for HorizontalTransform {
    fn default() -> Self {
        Self {
            scale: 1.into(),
            origin: crate::Number {
                value: 0.into(),
                unit: crate::Unit::Length,
            },
            offset: 0.into(),
        }
    }
}

/// Vector reveal state; independent of opacity, geometry and layout.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reveal {
    pub progress: Fraction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Fraction>,
    pub kind: RevealKind,
}
impl Default for Reveal {
    fn default() -> Self {
        Self {
            progress: 1.into(),
            span: None,
            kind: RevealKind::Create,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RevealKind {
    Create,
    Write,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub text: crate::text::Layout,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latex: Option<Arc<math::latex::Formula>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot: Option<Arc<math::projection::Plot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<Arc<math::view::Placement>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<Arc<math::trace::Trace>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_depth: Option<[f32; 3]>,
    /// Generated geometry positions are already expressed relative to the chart center.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projected_anchor: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_normal: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_face: Option<Arc<math::spatial::Face>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_path: Option<Arc<Vec<f32>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_pressure: Option<Arc<Vec<f32>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_gradient: Option<[f32; 2]>,
    #[serde(skip)]
    pub spatial_stroke: Option<Arc<math::spatial::Stroke>>,
    pub x_align: Align,
    pub y_align: Align,
    /// Absolute children keep their parent-local coordinates instead of entering flow.
    #[serde(default)]
    pub position_mode: PositionMode,
    /// Fixed native-composition translation added after the relative position.
    #[serde(default)]
    pub position_offset: [f64; 2],
    pub direction: Option<Direction>,
    pub gap: Fraction,
    pub width: Option<crate::Number>,
    pub height: Option<crate::Number>,
    pub padding: Fraction,
    #[serde(default, skip_serializing_if = "CornerRadius::is_zero")]
    pub corner_radius: CornerRadius,
    pub justify: Justify,
    pub align: Align,
    pub wrap: bool,
    #[serde(default)]
    pub flex: bool,
    #[serde(default)]
    pub flex_grow: Fraction,
    #[serde(default)]
    pub flex_shrink: Fraction,
    #[serde(default)]
    pub flex_basis: Option<crate::Number>,
    #[serde(default)]
    pub overflow_x: Overflow,
    #[serde(default)]
    pub overflow_y: Overflow,
    /// Content offset inside the element's fixed viewport. Percentages use its overflow range.
    #[serde(default)]
    pub scroll: Option<Vec2>,
    #[serde(skip)]
    pub scroll_range: [f64; 2],
    #[serde(default, skip_serializing_if = "crate::CornerStyle::is_round")]
    pub corner_style: crate::CornerStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Arc<crate::Material>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ripple: Option<Arc<crate::ripple::Ripple>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Arc<Vec<ika::compositing::PixelEffect>>>,
    #[serde(default, skip_serializing_if = "crate::paint::StrokeStyle::is_default")]
    pub stroke_style: crate::paint::StrokeStyle,
}

define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum PositionMode ("position_mode") { #[default] Relative => "relative", Absolute => "absolute" }
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Overflow ("overflow") { #[default] Visible => "visible", Hidden => "hidden", Auto => "auto", Scroll => "scroll" }
}
impl Overflow {
    pub fn clips(self) -> bool {
        self != Self::Visible
    }
}

impl Layout {
    pub fn clips(&self) -> bool {
        self.overflow_x.clips() || self.overflow_y.clips()
    }
    pub fn configure_overflow(
        &mut self,
        overflow_x: Overflow,
        overflow_y: Overflow,
        scroll: Option<Vec2>,
    ) -> Result<(), String> {
        if !overflow_x.clips() && !overflow_y.clips() && scroll.is_some() {
            return Err(
                "scroll requires overflow=\"auto\", \"scroll\" or \"hidden\" on its container"
                    .into(),
            );
        }
        self.overflow_x = overflow_x;
        self.overflow_y = overflow_y;
        self.scroll = self
            .clips()
            .then(|| scroll.unwrap_or_else(|| Vec2::zero(crate::Unit::Length)));
        Ok(())
    }
    pub fn dimension_type() -> crate::Type {
        crate::Type::union_of([crate::Type::length(), crate::Type::percent()])
    }
}

macro_rules! native_enum {
    ($name:ident, $documentation:literal, {$($(#[$attribute:meta])* $variant:ident => $description:literal),* $(,)?}) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $($(#[$attribute])* $variant),* }
        impl crate::NativeEnum for $name {
            const NAME: &'static str = stringify!($name);
            const VARIANTS: &'static [(&'static str, Self)] = &[$((stringify!($variant), Self::$variant)),*];
            const DOCUMENTATION: &'static str = $documentation;
            const VARIANT_DOCUMENTATION: &'static [(&'static str, &'static str)] = &[$((stringify!($variant), $description)),*];
        }
    };
}
native_enum! {
    Align, "Alignment of an item within the available space.", {
        Start => "Align the item with the leading edge.",
        #[default]
        Center => "Center the item between the two edges.",
        End => "Align the item with the trailing edge.",
    }
}
native_enum! {
    Justify, "Distribution of children along a layout's main axis.", {
        #[default]
        Start => "Pack children against the leading edge.",
        Center => "Center the children as a group.",
        End => "Pack children against the trailing edge.",
        SpaceBetween => "Put all free space in the gaps between children.",
        SpaceAround => "Distribute free space around every child, with half gaps at the two edges.",
        SpaceEvenly => "Use equal gaps between children and at the two edges.",
    }
}
impl Align {
    pub fn fraction(self) -> Fraction {
        match self {
            Self::Start => 0.into(),
            Self::Center => Fraction::new(1u64, 2u64),
            Self::End => 1.into(),
        }
    }
}

define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
    pub enum Direction ("flex_direction") { Row => "row", Column => "column" }
}

define_properties! {
    Camera2D            => (other,      false, _,                  ty(math::view::Camera::ty())),
    AttachmentOffset    => (other,      false, _,                  ty(math::path::point_type())),
    Texture             => (other,      false, _,                  ty(crate::Type::union_of([crate::Type::Texture, crate::Type::Shader]))),
    ChartGeometry       => (other,      false, _,                  exact(crate::Type::Element)),
    PlotProgress        => (plot,       false, _,                  plot()),
    PlotCamera          => (plot,       false, _,                  plot()),
    PlotDepth           => (plot,       false, _,                  plot()),
    PlotDensityGrid     => (plot,       false, _,                  plot()),
    PlotHistory         => (plot,       false, _,                  plot()),
    PlotStrandInstances => (plot,       false, _,                  plot()),
    PlotStrandIds       => (plot,       false, _,                  plot()),
    PlotWind            => (plot,       false, _,                  plot()),
    PlotWater           => (plot,       false, _,                  plot()),
    PlotRayLight        => (plot,       false, _,                  plot()),
    PlotSeries          => (plot,       false, _,                  plot()),
    PlotPoints          => (plot,       false, _,                  plot()),
    PlotPaint           => (plot,       false, _,                  plot()),
    PlotRadius          => (plot,       false, _,                  plot()),
    PlotStrokeWidth     => (plot,       false, _,                  plot()),
    Position            => (other,      false, "position",         ty(crate::Type::coordinates())),
    PositionMode        => (other,      false, "position_mode",    ty(PositionMode::ty())),
    Overflow            => (other,      false, "overflow",         ty(Overflow::ty())),
    OverflowX           => (other,      false, "overflow_x",       ty(Overflow::ty())),
    OverflowY           => (other,      false, "overflow_y",       ty(Overflow::ty())),
    Scroll              => (other,      false, "scroll",           ty(crate::Type::coordinates())),
    Rotation            => (other,      false, "rotation",         scalar(crate::Unit::Angle)),
    Scale               => (other,      true,  "scale",            scalar(crate::Unit::Number)),
    StretchX            => (other,      true,  _,                  scalar(crate::Unit::Number)),
    Opacity             => (other,      true,  "opacity",          scalar(crate::Unit::Number)),
    Fill                => (other,      true,  "fill",             ty(crate::Paint::ty())),
    Reveal              => (other,      true,  "progress",         scalar(crate::Unit::Number)),
    PathSpan            => (other,      true,  "span",             scalar(crate::Unit::Number)),
    Latex               => (other,      true,  _,                  exact(crate::Type::Element)),
    Radius              => (other,      true,  "radius",           scalar(crate::Unit::Length)),
    Width               => (other,      true,  "width",            scalar(crate::Unit::Length | crate::Unit::Percent)),
    Height              => (other,      true,  "height",           scalar(crate::Unit::Length | crate::Unit::Percent)),
    Text                => (other,      false, "text",             ty(crate::Type::String)),
    WhiteSpace          => (other,      false, "white_space",      ty(crate::text::WhiteSpace::ty())),
    OverflowWrap        => (other,      false, "overflow_wrap",    ty(crate::text::OverflowWrap::ty())),
    Font                => (code_input, false, "font",             ty(crate::Type::Font)),
    FontSize            => (code_input, true,  "font_size",        ty(crate::Type::length())),
    XAlign              => (other,      false, "x_align",          exact(<Align as crate::NativeEnum>::ty())),
    YAlign              => (other,      false, "y_align",          exact(<Align as crate::NativeEnum>::ty())),
    Code                => (code,       false, "code",             ty(crate::Type::String)),
    CodeLanguage        => (code,       false, "lang",             ty(crate::code::Language::ty())),
    CodeTheme           => (code,       false, "theme",            ty(crate::code::values::theme_type())),
    CodeSpans           => (code,       false, "spans",            ty(crate::Type::list(crate::code::values::span_type()))),
    CodeLineHeight      => (code,       false, "line_height",      ty(crate::Type::length())),
    CodeTabSize         => (code,       false, "tab_size",         ty(crate::Type::number())),
    CodeLineNumbers     => (code,       false, "line_numbers",     ty(crate::Type::Bool)),
    CodeScopeIndicators => (code,       false, "scope_indicators", ty(crate::Type::Bool)),
    FontWeight          => (other,      true,  "font_weight",      scalar(crate::Unit::Number)),
    TextCursors         => (other,      false, "cursors",          ty(crate::text::Cursor::list_type())),
    Material            => (other,      false, "material",         ty(crate::Material::ty())),
    Morph               => (other,      true,  _,                  reject()),
    Ripple              => (other,      false, _,                  reject()),
    CornerStyle         => (other,      false, "corner_style",     ty(crate::CornerStyle::ty())),
    Effects             => (other,      false, "effects",          ty(crate::effect::list_type())),
    PathSegments        => (other,      false, "segments",         ty(math::path::segments_type())),
}

fn checked_number(
    value: &Value,
    unit: crate::Unit,
    min: Option<Fraction>,
    max: Option<Fraction>,
    msg: &str,
) -> Result<Fraction, String> {
    let n = value.number()?;
    if n.unit != unit
        || !math::finite(&n.value)
        || min.is_some_and(|m| n.value < m)
        || max.is_some_and(|m| n.value > m)
    {
        return Err(msg.into());
    }
    Ok(n.value)
}

fn is_zero_value(value: &Value) -> bool {
    value.number().is_ok_and(|n| n.value.is_zero())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub element: Element,
    pub property: Property,
    pub to: Value,
    pub from: Option<Value>,
    #[serde(default)]
    pub reveal: Option<RevealKind>,
    #[serde(default)]
    pub horizontal: Option<HorizontalTransform>,
    #[serde(default)]
    pub easing: Option<Easing>,
}

pub use ika::animation::Easing;

pub fn easing_type() -> crate::Type {
    crate::Type::string_choices(Easing::names())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default)]
    pub curve: Option<Arc<crate::curve::Curve>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morph: Option<Arc<math::morph::Morph>>,
    /// Original interpolation extent when a temporal viewport clips the writer.
    #[serde(default)]
    pub interpolation: Option<(Fraction, Fraction)>,
    #[serde(default)]
    pub cycle: Option<crate::math::cycle::Cycle>,
    pub start: Fraction,
    pub end: Fraction,
    pub from: Value,
    pub to: Value,
    pub easing: Easing,
    /// Constrained visual properties must not overshoot their valid endpoints.
    #[serde(default)]
    pub bounded: bool,
    #[serde(default)]
    pub reveal: Option<RevealKind>,
    #[serde(default)]
    pub horizontal: Option<HorizontalTransform>,
}

impl timeline_diff::TimedEvent for Track {
    fn start(&self) -> Fraction {
        self.start
    }
    fn end(&self) -> Fraction {
        self.end
    }
    fn cycle(&self) -> Option<crate::math::cycle::Cycle> {
        self.cycle
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    #[serde(default)]
    pub cycle: Option<crate::math::cycle::Cycle>,
    pub birth: Fraction,
    pub element: Element,
}
impl Layer {
    pub fn visible_at(&self, time: Fraction) -> Result<bool, String> {
        Ok(self.birth <= self.cycle.map_or(Ok(time), |c| c.time(time))?)
    }
}

/// Host-supplied output settings. Scripts cannot modify these values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub rate: Fraction,
    pub dpi: u32,
}
impl Default for Viewport {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            rate: 30.into(),
            dpi: 96,
        }
    }
}
impl Viewport {
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0
            || self.height == 0
            || self.dpi == 0
            || !math::finite(&self.rate)
            || self.rate <= Fraction::zero()
        {
            Err(
                "external viewport requires positive width, height, DPI and finite frame rate"
                    .into(),
            )
        } else {
            Ok(())
        }
    }
    pub fn logical_size(&self) -> (Fraction, Fraction) {
        (
            Fraction::new(u64::from(self.width) * 72, u64::from(self.dpi)),
            Fraction::new(u64::from(self.height) * 72, u64::from(self.dpi)),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub dpi: u32,
    pub width: u32,
    pub height: u32,
    pub rate: Fraction,
    pub duration: Fraction,
    /// Finite compiled prefix followed by an explicit indefinite hold or cycle.
    #[serde(default)]
    pub indefinite: bool,
    pub background: Color,
    pub layers: Vector<Layer>,
    #[serde(default, skip_serializing_if = "Vector::is_empty")]
    pub audio: Vector<crate::audio::Event>,
    /// Each property has its own sorted track index; sampling uses binary search.
    pub tracks: OrdMap<String, OrdMap<Property, Vector<Track>>>,
    #[serde(default)]
    pub reactive: crate::reactive::ReactiveGraph,
    #[serde(default)]
    pub list_views: crate::list_views::ListViews,
    /// COW preparation metadata. The actual visual state is in list_views/tracks.
    #[serde(default)]
    pub code_views: OrdMap<String, Arc<crate::code::view::State>>,
    pub(crate) element_index: OrdMap<String, Vector<usize>>,
    #[serde(default)]
    pub(crate) flow_controlled: OrdSet<String>,
}

impl Default for Animation {
    fn default() -> Self {
        Self::for_viewport(&Viewport::default())
    }
}
impl Animation {
    pub fn for_viewport(viewport: &Viewport) -> Self {
        Self {
            dpi: viewport.dpi,
            width: viewport.width,
            height: viewport.height,
            rate: viewport.rate,
            duration: Fraction::zero(),
            indefinite: false,
            background: Color::parse("window_bg_dark").expect("shared Adwaita background color"),
            layers: Vector::new(),
            audio: Vector::new(),
            tracks: OrdMap::new(),
            reactive: Default::default(),
            list_views: Default::default(),
            code_views: OrdMap::new(),
            element_index: OrdMap::new(),
            flow_controlled: OrdSet::new(),
        }
    }
}

impl Element {
    pub fn new(id: impl Into<String>, geometry: impl Into<Arc<Geometry>>) -> Self {
        Self {
            id: id.into(),
            geometry: geometry.into(),
            position: Vec2::zero(crate::Unit::Length),
            rotation: 0.into(),
            scale: 1.into(),
            opacity: 1.into(),
            fill: crate::Color::from([0.into(); 4]).into(),
            stroke: None,
            reveal: Reveal::default(),
            horizontal: HorizontalTransform::default(),
            layout: Layout::default(),
        }
    }

    pub fn reset_transform(&mut self) {
        self.position = Vec2::zero(crate::Unit::Length);
        self.rotation = 0.into();
        self.scale = 1.into();
        self.horizontal = HorizontalTransform::default();
    }
    pub(crate) fn visit_ids<'a>(&'a self, visit: &mut impl FnMut(&'a str)) {
        visit(&self.id);
        if let Some(children) = self.geometry.children() {
            for child in children {
                child.visit_ids(visit);
            }
        }
    }

    fn set_image_asset(&mut self, asset: Arc<crate::media::Asset>) -> Result<(), String> {
        let [w, h] = math::media::element_size(
            [asset.width, asset.height],
            self.layout.width,
            self.layout.height,
        )?;
        let Geometry::Media {
            asset: cur,
            width,
            height,
            ..
        } = Arc::make_mut(&mut self.geometry)
        else {
            return Err(format!("{} is not an Image", self.id));
        };
        if matches!(cur.source(), crate::media::Source::Icon(_)) {
            return Err("Icon artwork is set by its name when constructed".into());
        }
        (*cur, *width, *height) = (asset, w, h);
        Ok(())
    }

    pub fn corner_radius(&self) -> &CornerRadius {
        match self.geometry.as_ref() {
            Geometry::Box { radius, .. } => radius,
            _ => &self.layout.corner_radius,
        }
    }

    pub fn set_corner_radius(&mut self, value: CornerRadius) {
        if matches!(self.geometry.as_ref(), Geometry::Box { .. }) {
            let Geometry::Box { radius, .. } = Arc::make_mut(&mut self.geometry) else {
                unreachable!()
            };
            *radius = value;
        } else {
            self.layout.corner_radius = value;
        }
    }

    pub fn resolved_corner_radius(&self) -> Result<Fraction, String> {
        let radius = self.corner_radius();
        if let CornerRadius::Fixed(v) = radius {
            return Ok(*v);
        }
        let dim = |v: Option<crate::Number>| {
            v.filter(|n| n.unit == crate::Unit::Length)
                .map(|n| n.value)
                .ok_or("a pill radius needs resolved dimensions")
        };
        if [self.layout.width, self.layout.height]
            .into_iter()
            .flatten()
            .any(|n| n.unit == crate::Unit::Percent)
        {
            return Err("a relative pill's radius depends on its parent and is resolved during layout; provide an explicit fixed radius when reading .radius in source".into());
        }
        let (w, h) = match self.geometry.as_ref() {
            Geometry::Media { width, height, .. } => (*width, *height),
            _ => (dim(self.layout.width)?, dim(self.layout.height)?),
        };
        Ok(radius.resolve(w, h))
    }

    fn update_text<T>(
        &mut self,
        label: &str,
        next: T,
        unchanged: impl FnOnce(&Arc<str>, &crate::Font, &Fraction, &Layout, &T) -> bool,
        apply: impl FnOnce(&mut Arc<str>, &mut crate::Font, &mut Fraction, &mut Layout, T),
    ) -> Result<(), String> {
        let Geometry::Text {
            text, font, size, ..
        } = self.geometry.as_ref()
        else {
            return Err(format!("{} does not have {label}", self.id));
        };
        if unchanged(text, font, size, &self.layout, &next) {
            return Ok(());
        }
        if let Geometry::Text {
            text,
            font,
            size,
            pending,
            ..
        } = Arc::make_mut(&mut self.geometry)
        {
            apply(text, font, size, &mut self.layout, next);
            *pending = true;
        }
        Ok(())
    }

    pub fn property(&self, property: Property) -> Result<Value, String> {
        if matches!(self.geometry.as_ref(), Geometry::Code { .. })
            && property.code_input_type().is_some()
        {
            return crate::code::view::property(self.geometry.as_ref(), property);
        }
        if property.is_plot() {
            return math::projection::Plot::property(self, property);
        }
        if property.is_code() {
            return Err(format!("{} is not a Code", self.id));
        }
        if let Some(n) = match property {
            Property::Width => self.layout.width,
            Property::Height => self.layout.height,
            _ => None,
        } {
            return Ok(Value::Number(n));
        }
        Ok(match property {
            Property::Camera2D | Property::AttachmentOffset => self
                .layout
                .placement
                .as_deref()
                .ok_or("missing 2D placement")?
                .property(property)?,
            Property::Morph | Property::ChartGeometry => Value::Element(Arc::new(self.clone())),
            Property::Latex => Value::Element(Arc::new(math::latex::content(self)?.clone())),
            Property::Material => self
                .layout
                .material
                .as_deref()
                .map(crate::Material::value)
                .transpose()?
                .unwrap_or(Value::None),
            Property::Ripple => self
                .layout
                .ripple
                .as_ref()
                .map_or(Value::None, |r| r.value()),
            Property::CornerStyle => Value::String(self.layout.corner_style.name().into()),
            Property::Effects => crate::effect::list_value(
                self.layout.effects.as_deref().map_or(&[], Vec::as_slice),
            )?,
            Property::TextCursors => Value::List(crate::List::typed(
                crate::text::Cursor::ty(),
                self.layout
                    .text
                    .cursors
                    .iter()
                    .map(crate::text::Cursor::value)
                    .collect(),
            )),
            Property::Position => {
                Value::from_vector(self.position.values.to_vec(), self.position.unit)?
            }
            Property::PositionMode => Value::String(self.layout.position_mode.name().into()),
            Property::WhiteSpace => Value::String(
                self.layout
                    .text
                    .recipe(matches!(self.geometry.as_ref(), Geometry::Code { .. }))
                    .white_space
                    .name()
                    .into(),
            ),
            Property::OverflowWrap => {
                Value::String(self.layout.text.recipe(false).overflow_wrap.name().into())
            }
            Property::Overflow | Property::OverflowX | Property::OverflowY => {
                if property == Property::Overflow
                    && self.layout.overflow_x != self.layout.overflow_y
                {
                    return Err(
                        "overflow axes differ; read overflow_x or overflow_y separately".into(),
                    );
                }
                Value::String(
                    (if property == Property::OverflowY {
                        self.layout.overflow_y
                    } else {
                        self.layout.overflow_x
                    })
                    .name()
                    .into(),
                )
            }
            Property::Scroll => {
                let s = self
                    .layout
                    .scroll
                    .unwrap_or(Vec2::zero(crate::Unit::Length));
                Value::from_vector(s.values.to_vec(), s.unit)?
            }
            Property::Rotation => Value::num(self.rotation, crate::Unit::Angle),
            Property::PathSegments => match self.geometry.as_ref() {
                Geometry::Path { segments, .. } => math::path::value(segments)?,
                _ => return Err(format!("{} has no path geometry", self.id)),
            },
            Property::Scale => Value::scalar(self.scale),
            Property::StretchX => Value::scalar(self.horizontal.scale),
            Property::Opacity => Value::scalar(self.opacity),
            Property::Reveal => Value::scalar(self.reveal.progress),
            Property::PathSpan => Value::scalar(self.reveal.span.unwrap_or(1.into())),
            Property::Fill => self.fill.value(),
            Property::XAlign => crate::NativeEnum::variant_value(self.layout.x_align),
            Property::YAlign => crate::NativeEnum::variant_value(self.layout.y_align),
            Property::Texture => match self.geometry.as_ref() {
                Geometry::Media { asset, .. } => match asset.source() {
                    crate::media::Source::Texture(t) => Value::Texture(t.clone()),
                    crate::media::Source::Icon(_) => {
                        return Err("Icon uses bundled vector artwork".into());
                    }
                    _ => return Err(
                        "this Image has an encoded source; read<Texture> to access editable pixels"
                            .into(),
                    ),
                },
                _ => return Err(format!("{} is not an Image", self.id)),
            },
            Property::Text | Property::Font | Property::FontSize | Property::FontWeight => {
                let Geometry::Text {
                    text, font, size, ..
                } = self.geometry.as_ref()
                else {
                    let label = match property {
                        Property::Text => "text content",
                        Property::Font => "a font",
                        Property::FontSize => "a font size",
                        _ => "a font weight",
                    };
                    return Err(format!("{} does not have {label}", self.id));
                };
                match property {
                    Property::Text => Value::String(text.clone()),
                    Property::Font => Value::Font(font.clone()),
                    Property::FontSize => Value::length(*size),
                    _ => Value::scalar(self.layout.text.font_weight()),
                }
            }
            Property::Radius | Property::Width | Property::Height => {
                Value::length(match (property, self.geometry.as_ref()) {
                    (Property::Radius, Geometry::Circle { radius }) => *radius,
                    (
                        Property::Radius,
                        Geometry::Box { .. } | Geometry::Media { .. } | Geometry::Code { .. },
                    ) => self.resolved_corner_radius()?,
                    (
                        Property::Width,
                        Geometry::Media { width, .. }
                        | Geometry::Line { width, .. }
                        | Geometry::Polyline { width, .. }
                        | Geometry::Path {
                            width: Some(width), ..
                        },
                    ) => *width,
                    (Property::Height, Geometry::Media { height, .. }) => *height,
                    (
                        Property::Width | Property::Height,
                        Geometry::Box { .. } | Geometry::Code { .. },
                    ) => {
                        let axis = if property == Property::Width {
                            "width"
                        } else {
                            "height"
                        };
                        return Err(format!(
                            "{}.{axis} is automatic; provide an explicit {axis} before reading it",
                            self.id
                        ));
                    }
                    _ => {
                        return Err(format!(
                            "{} does not have a {property:?} geometry property",
                            self.id
                        ));
                    }
                })
            }
            _ => unreachable!("plot/code properties handled above"),
        })
    }

    pub fn set(&mut self, property: Property, value: Value) -> Result<(), String> {
        if matches!(self.geometry.as_ref(), Geometry::Code { .. })
            && property.code_input_type().is_some()
        {
            return crate::code::view::set(Arc::make_mut(&mut self.geometry), property, value);
        }
        if property.is_plot() {
            return math::projection::Plot::set(self, property, value);
        }
        if property.is_code() {
            return Err(format!("{} is not a Code", self.id));
        }
        match property {
            Property::Morph | Property::ChartGeometry => {
                let next = value.element()?;
                if property == Property::ChartGeometry {
                    if self.id != next.id {
                        return Err("live chart identity cannot change".into());
                    }
                    self.layout.plot = next.layout.plot.clone();
                    self.layout.position_offset = next.layout.position_offset;
                } else {
                    self.layout.corner_style = next.layout.corner_style;
                }
                self.geometry = next.geometry.clone();
                self.layout.width = next.layout.width;
                self.layout.height = next.layout.height;
            }
            Property::Camera2D | Property::AttachmentOffset => {
                Arc::make_mut(
                    self.layout
                        .placement
                        .as_mut()
                        .ok_or("missing 2D placement")?,
                )
                .set(property, &value)?;
            }
            Property::Effects => self.layout.effects = crate::effect::list(&value)?,
            Property::Ripple | Property::Material | Property::CornerStyle => {
                if !matches!(self.geometry.as_ref(), Geometry::Box { .. }) {
                    return Err(format!("{} is not a Box", self.id));
                }
                match property {
                    Property::Ripple => {
                        self.layout.ripple = (value != Value::None)
                            .then(|| crate::ripple::Ripple::from_value(&value).map(Arc::new))
                            .transpose()?
                    }
                    Property::Material => {
                        self.layout.material = Some(Arc::new(crate::Material::from_value(&value)?))
                    }
                    _ => self.layout.corner_style = crate::CornerStyle::parse(value.string()?)?,
                }
            }
            Property::Latex => {
                math::latex::content(self)?;
                let Value::Element(content) = value else {
                    return Err("LaTeX animation requires typeset formula content".into());
                };
                if content.layout.latex.is_none() {
                    return Err("LaTeX animation requires typeset formula content".into());
                }
                Arc::make_mut(&mut self.geometry)
                    .children_mut()
                    .expect("LaTeX Box")
                    .set(0, content.as_ref().clone());
            }
            Property::TextCursors => {
                self.layout.text.cursors = crate::text::Cursor::list(&value)?;
                self.layout.text.resolved = None;
            }
            Property::XAlign | Property::YAlign => {
                use crate::NativeEnum;
                let Value::Variant { ty, tag, fields } = value else {
                    return Err("alignment requires Align.Start, Align.Center or Align.End".into());
                };
                if *ty != Align::ty() || !fields.is_empty() {
                    return Err("alignment requires an Align enum value".into());
                }
                let align = Align::from_name(&tag)?;
                if property == Property::XAlign {
                    self.layout.x_align = align;
                } else {
                    self.layout.y_align = align;
                }
            }
            Property::WhiteSpace => {
                self.layout.text.white_space =
                    Some(crate::text::WhiteSpace::parse(value.string()?)?)
            }
            Property::OverflowWrap => {
                self.layout.text.overflow_wrap =
                    Some(crate::text::OverflowWrap::parse(value.string()?)?)
            }
            Property::Texture => {
                let asset = match value {
                    Value::Shader(k) => crate::media::Asset::from_kernel(k),
                    Value::Texture(t) => {
                        if matches!(self.geometry.as_ref(), Geometry::Media { asset, .. } if matches!(asset.source(), crate::media::Source::Texture(cur) if Arc::ptr_eq(cur, &t)))
                        {
                            return Ok(());
                        }
                        crate::media::Asset::from_texture(t)
                    }
                    _ => {
                        return Err(
                            "Image src requires a Texture or Shader during retained playback"
                                .into(),
                        );
                    }
                };
                self.set_image_asset(Arc::new(asset))?;
            }
            Property::Text => {
                let Value::String(next) = value else {
                    return Err("expected a string".into());
                };
                if next.len() > math::format::MAX_OUTPUT_BYTES {
                    return Err("text content exceeds its byte budget".into());
                }
                self.update_text(
                    "text content",
                    next,
                    |t, _, _, _, next| t == next,
                    |t, _, _, _, next| *t = next,
                )?;
            }
            Property::Font => {
                let Value::Font(next) = value else {
                    return Err("font requires a Font value".into());
                };
                next.validate()?;
                self.update_text(
                    "a font",
                    next,
                    |_, f, _, _, next| f == next,
                    |_, f, _, _, next| *f = next,
                )?;
            }
            Property::FontSize => {
                let next = checked_number(
                    &value,
                    crate::Unit::Length,
                    Some(0.into()),
                    None,
                    "font size requires a finite positive Length",
                )?;
                if next.is_zero() {
                    return Err("font size requires a finite positive Length".into());
                }
                self.update_text(
                    "a font size",
                    next,
                    |_, _, s, _, next| s == next,
                    |_, _, s, _, next| *s = next,
                )?;
            }
            Property::FontWeight => {
                let next = crate::text::parse_font_weight(&value)?;
                self.update_text(
                    "a font weight",
                    next,
                    |_, _, _, l, next| l.text.font_weight() == *next,
                    |_, _, _, l, next| l.text.font_weight = Some(next),
                )?;
            }
            Property::PositionMode => {
                self.layout.position_mode = PositionMode::parse(value.string()?)?
            }
            Property::Overflow | Property::OverflowX | Property::OverflowY => {
                let mode = Overflow::parse(value.string()?)?;
                let x = if property == Property::OverflowY {
                    self.layout.overflow_x
                } else {
                    mode
                };
                let y = if property == Property::OverflowX {
                    self.layout.overflow_y
                } else {
                    mode
                };
                let scroll =
                    self.layout
                        .scroll
                        .filter(|_| x.clips() || y.clips())
                        .map(|mut offset| {
                            for (axis, m) in [x, y].into_iter().enumerate() {
                                if !m.clips() {
                                    offset.values[axis] = 0.;
                                }
                            }
                            offset
                        });
                self.layout.configure_overflow(x, y, scroll)?;
                for (axis, m) in [x, y].into_iter().enumerate() {
                    if !m.clips() {
                        self.layout.scroll_range[axis] = 0.;
                    }
                }
            }
            Property::Scroll => {
                let offset = value.vec2()?;
                crate::scrolling::validate(self, offset)?;
                self.layout.scroll = Some(offset);
            }
            Property::PathSpan => {
                if !matches!(
                    self.geometry.as_ref(),
                    Geometry::Path { width: Some(_), .. }
                ) {
                    return Err("Path span requires a stroke. Set width on closed paths".into());
                }
                self.reveal.span = Some(checked_number(
                    &value,
                    crate::Unit::Number,
                    Some(0.into()),
                    Some(1.into()),
                    "Path span requires a finite Number in [0,1]",
                )?);
            }
            Property::Position => self.position = value.vec2()?,
            Property::PathSegments => {
                let Geometry::Path {
                    start,
                    segments,
                    bounds,
                    closed,
                    ..
                } = Arc::make_mut(&mut self.geometry)
                else {
                    return Err(format!("{} has no path geometry", self.id));
                };
                let next = math::path::parse(&value)?;
                if next != **segments {
                    *bounds = math::path::bounds(&math::path::build(*start, &next, *closed)?);
                    *segments = Arc::new(next);
                }
            }
            Property::Rotation
            | Property::Scale
            | Property::StretchX
            | Property::Opacity
            | Property::Reveal => {
                let (dst, unit, min, max, msg) = match property {
                    Property::Rotation => (
                        &mut self.rotation,
                        crate::Unit::Angle,
                        None,
                        None,
                        "rotation requires a finite Angle",
                    ),
                    Property::Scale => (
                        &mut self.scale,
                        crate::Unit::Number,
                        Some(0.into()),
                        None,
                        "scale requires a finite nonnegative Number",
                    ),
                    Property::StretchX => (
                        &mut self.horizontal.scale,
                        crate::Unit::Number,
                        Some(0.into()),
                        None,
                        "horizontal scale must be a finite nonnegative Number",
                    ),
                    Property::Opacity => (
                        &mut self.opacity,
                        crate::Unit::Number,
                        Some(0.into()),
                        Some(1.into()),
                        "opacity requires a finite Number in [0,1]",
                    ),
                    _ => (
                        &mut self.reveal.progress,
                        crate::Unit::Number,
                        Some(0.into()),
                        Some(1.into()),
                        "reveal progress must be a finite Number in [0,1]",
                    ),
                };
                *dst = checked_number(&value, unit, min, max, msg)?;
            }
            Property::Fill => self.fill = crate::Paint::from_value(&value)?,
            Property::Radius
                if matches!(
                    self.geometry.as_ref(),
                    Geometry::Box { .. } | Geometry::Media { .. } | Geometry::Code { .. }
                ) =>
            {
                self.set_corner_radius(CornerRadius::from_value(&value)?);
            }
            Property::Radius | Property::Width | Property::Height => {
                let number = value.number()?;
                let radial = matches!(self.geometry.as_ref(), Geometry::Circle { .. });
                let positive = !matches!(self.geometry.as_ref(), Geometry::Box { .. })
                    && (property != Property::Radius || radial);
                let stroke_width = property == Property::Width
                    && matches!(
                        self.geometry.as_ref(),
                        Geometry::Line { .. } | Geometry::Polyline { .. } | Geometry::Path { .. }
                    );
                let relative =
                    matches!(property, Property::Width | Property::Height) && !stroke_width;
                if !(number.unit == crate::Unit::Length
                    || relative && number.unit == crate::Unit::Percent)
                    || !math::finite(&number.value)
                    || number.value < Fraction::zero()
                    || positive && number.value.is_zero()
                {
                    return Err(format!(
                        "{property:?} requires a finite {} Length",
                        if positive { "positive" } else { "nonnegative" }
                    ));
                }
                if property == Property::Radius && !radial {
                    return Err(format!(
                        "{} does not have a Radius geometry property",
                        self.id
                    ));
                }
                if relative {
                    if property == Property::Width {
                        self.layout.width = Some(number);
                    } else {
                        self.layout.height = Some(number);
                    }
                    if !matches!(self.geometry.as_ref(), Geometry::Media { .. }) {
                        return Ok(());
                    }
                }
                match (property, Arc::make_mut(&mut self.geometry)) {
                    (Property::Radius, Geometry::Circle { radius }) => *radius = number.value,
                    (
                        Property::Width | Property::Height,
                        Geometry::Media {
                            asset,
                            width,
                            height,
                            ..
                        },
                    ) => {
                        let axis = usize::from(property == Property::Height);
                        let other_set = if axis == 0 {
                            self.layout.height.is_some()
                        } else {
                            self.layout.width.is_some()
                        };
                        if !other_set {
                            [*width, *height] = math::media::aspect_size(
                                [asset.width, asset.height],
                                axis,
                                number.value,
                            )?;
                        } else if axis == 0 {
                            *width = number.value;
                        } else {
                            *height = number.value;
                        }
                    }
                    (
                        Property::Width,
                        Geometry::Line { width, .. } | Geometry::Polyline { width, .. },
                    ) => *width = number.value,
                    (Property::Width, Geometry::Path { width, .. }) => *width = Some(number.value),
                    _ => unreachable!("validated geometry property"),
                }
            }
            _ => unreachable!("plot/code properties handled above"),
        }
        Ok(())
    }

    pub fn find(&self, id: &str) -> Option<&Element> {
        if self.id == id {
            return Some(self);
        }
        self.geometry.children()?.iter().find_map(|v| v.find(id))
    }

    pub fn ids(&self, ids: &mut Vec<String>) {
        self.visit_ids(&mut |id| ids.push(id.to_owned()));
    }
}

impl Animation {
    pub(crate) fn check_flow_positions(&self, flow: &OrdSet<String>) -> Result<(), String> {
        for id in flow {
            if self.reactive.binding(id, Property::Position).is_some() {
                return Err(flow_position_error(id, &self.reactive));
            }
        }
        Ok(())
    }

    pub fn logical_size(&self) -> (Fraction, Fraction) {
        Viewport {
            width: self.width,
            height: self.height,
            rate: self.rate,
            dpi: self.dpi,
        }
        .logical_size()
    }

    pub fn sample(&self, time: Fraction) -> Result<Vec<Element>, String> {
        self.sample_with(time, |_, _| Ok(()))
    }

    pub fn sample_background(&self, time: Fraction) -> Result<Color, String> {
        let Some(node) = self.reactive.background else {
            return Ok(self.background.clone());
        };
        match self.reactive.sampler(time)?.value(node)? {
            Value::Color(c) => Ok(c),
            _ => Err("retained background must sample a Color".into()),
        }
    }

    /// Sample the canonical state once, resolving native descriptors in the same traversal.
    pub fn sample_with(
        &self,
        time: Fraction,
        mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
    ) -> Result<Vec<Element>, String> {
        timeline_diff::check_sample_time(time, "sample time")?;
        let mut sampler = self.reactive.sampler(time)?;
        let mut elements = Vec::new();
        for layer in &self.layers {
            if layer.visible_at(time)? {
                let mut element = layer.element.clone();
                self.sample_in_place(&mut element, time, &mut sampler, &mut native, true)?;
                elements.push(element);
            }
        }
        Ok(elements)
    }

    pub fn sample_element(&self, element: &Element, time: Fraction) -> Result<Element, String> {
        self.sample_element_with(element, time, |_, _| Ok(()))
    }

    pub fn sample_element_with(
        &self,
        element: &Element,
        time: Fraction,
        mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
    ) -> Result<Element, String> {
        let mut out = element.clone();
        let mut sampler = self.reactive.sampler(time)?;
        self.sample_in_place(&mut out, time, &mut sampler, &mut native, true)?;
        Ok(out)
    }

    fn property_tracks(&self, id: &str, property: Property) -> Option<&Vector<Track>> {
        self.tracks.get(id)?.get(&property)
    }

    fn check_reactive_property(&self, id: &str, property: Property) -> Result<(), String> {
        if property == Property::Position && self.flow_controlled.contains(id) {
            return Err(flow_position_error(id, &self.reactive));
        }
        if self.property_tracks(id, property).is_some() {
            return Err(format!(
                "retained property {id}.{property:?} also has a motion writer"
            ));
        }
        Ok(())
    }

    pub fn sample_property(
        &self,
        element: &Element,
        property: Property,
        time: Fraction,
    ) -> Result<Value, String> {
        if let Some(node) = self.reactive.binding(&element.id, property) {
            self.check_reactive_property(&element.id, property)?;
            return self.reactive.sampler(time)?.value(node);
        }
        if matches!(property, Property::Text | Property::Font)
            && matches!(element.geometry.as_ref(), Geometry::Text { .. })
            && let Some(state) = self.code_views.get(&element.id)
            && let Some(pres) = state.presentation(time)?
        {
            let snap = pres.current();
            return Ok(if property == Property::Text {
                Value::String(snap.document.text.clone())
            } else {
                Value::Font(snap.options.font.clone())
            });
        }
        self.property_tracks(&element.id, property)
            .map(|tracks| Track::at(tracks, time))
            .transpose()?
            .flatten()
            .map_or_else(
                || element.property(property),
                |track| track.sample_visual(property, time),
            )
    }

    pub(crate) fn sample_in_place(
        &self,
        out: &mut Element,
        time: Fraction,
        sampler: &mut crate::reactive::Sampler<'_>,
        native: &mut impl FnMut(&mut Element, Fraction) -> Result<(), String>,
        has_native: bool,
    ) -> Result<(), String> {
        if let Some(state) = self.code_views.get(&out.id)
            && let Some(value) = state.presentation(time)?
        {
            if matches!(out.geometry.as_ref(), Geometry::Text { .. }) {
                let snap = value.current();
                out.set(Property::Text, Value::String(snap.document.text.clone()))?;
                if self.reactive.binding(&out.id, Property::Font).is_none() {
                    out.set(Property::Font, Value::Font(snap.options.font.clone()))?;
                }
                if value.raw_progress > 0.into()
                    && value.raw_progress < 1.into()
                    && let Geometry::Text { edit, pending, .. } = Arc::make_mut(&mut out.geometry)
                {
                    *edit = Some(Arc::new(crate::text::EditFrame {
                        presentation: value,
                        fragments: Vector::new(),
                    }));
                    *pending = true;
                }
            } else if let Geometry::Code {
                presentation,
                pending,
                ..
            } = Arc::make_mut(&mut out.geometry)
            {
                *pending = true;
                *presentation = Some(value);
            }
        }
        use math::projection::Plot;
        if let Some(properties) = self.reactive.properties(&out.id) {
            let mut pending_plot = None;
            for (&property, &node) in properties {
                self.check_reactive_property(&out.id, property)?;
                if Plot::property_type(property).is_some() {
                    let plot = out
                        .layout
                        .plot
                        .as_deref()
                        .ok_or("plot property requires projected geometry")?;
                    pending_plot
                        .get_or_insert_with(|| plot.clone())
                        .apply(property, sampler.value(node)?)?;
                } else if property == Property::Texture
                    && let Some(image) = sampler.shader_image(node)?
                {
                    out.set_image_asset(image)?;
                } else {
                    out.set(property, sampler.value(node)?)?;
                }
            }
            if let Some(plot) = pending_plot {
                Plot::update(out, plot)?;
            }
        }
        if let Some(plot) = out.layout.plot.as_ref().filter(|p| p.needs_projection(out)) {
            Plot::update(out, plot.as_ref().clone())?;
        }
        if let Some(properties) = self.tracks.get(&out.id) {
            for (&property, tracks) in properties {
                if let Some(track) = Track::at(tracks, time)? {
                    out.set(property, track.sample_visual(property, time)?)?;
                    if let Some(h) = track.horizontal {
                        (out.horizontal.origin, out.horizontal.offset) = (h.origin, h.offset);
                    }
                    if let Some(kind) = track.reveal {
                        out.reveal.kind = kind;
                    }
                }
            }
        }
        if let Some(trace) = out.layout.trace.clone() {
            trace.sample(self, out, time, sampler)?;
        }
        if let Some(children) = self.list_views.visual_children(&out.id, time)? {
            let Geometry::Box {
                children: current, ..
            } = Arc::make_mut(&mut out.geometry)
            else {
                return Err("list view requires a Box container".into());
            };
            *current = children;
        }
        native(out, time)?;
        if let Some(children) = out.geometry.children()
            && !children.is_empty()
            && (has_native || children.iter().any(|c| self.subtree_needs_sample(c)))
            && let Some(children) = Arc::make_mut(&mut out.geometry).children_mut()
        {
            for child in children {
                if has_native || self.subtree_needs_sample(child) {
                    self.sample_in_place(child, time, sampler, native, has_native)?;
                }
            }
        }
        Ok(())
    }

    fn subtree_needs_sample(&self, el: &Element) -> bool {
        el.layout.trace.is_some()
            || self.code_views.contains_key(&el.id)
            || self.reactive.properties(&el.id).is_some()
            || self.tracks.contains_key(&el.id)
            || self.list_views.view_cell(&el.id).is_some()
            || el
                .layout
                .plot
                .as_ref()
                .is_some_and(|p| p.needs_projection(el))
            || el
                .geometry
                .children()
                .is_some_and(|c| c.iter().any(|child| self.subtree_needs_sample(child)))
    }

    pub fn find(&self, id: &str) -> Option<&Element> {
        let path = self.element_index.get(id).filter(|p| !p.is_empty());
        let Some(path) = path else {
            return self.list_views.find(id);
        };
        let mut el = &self.layers.get(*path.front()?)?.element;
        for &index in path.iter().skip(1) {
            el = el.geometry.children()?.get(index)?;
        }
        Some(el)
    }

    pub fn element_count(&self) -> usize {
        self.element_index.len()
    }

    pub fn add(&mut self, element: Element, birth: Fraction) -> Result<(), String> {
        let mut flow = OrdSet::new();
        collect_flow_positions(&element, &self.reactive, &mut flow);
        self.check_flow_positions(&flow)?;
        let mut unique = std::collections::BTreeSet::new();
        let mut duplicate = None;
        element.visit_ids(&mut |id| {
            if duplicate.is_some() {
                return;
            }
            let owned_here = self.list_views.owner(id).is_some_and(|cell| {
                self.list_views.view_cell(&element.id) == Some(cell)
                    || self.list_views.views_in(&element, cell)
            });
            if !unique.insert(id)
                || self.element_index.get(id).is_some_and(|p| !p.is_empty())
                || self.list_views.find(id).is_some() && !owned_here
            {
                duplicate = Some(id.to_owned());
            }
        });
        if let Some(id) = duplicate {
            return Err(format!("duplicate element identity '{id}'"));
        }
        fn index(el: &Element, path: &mut Vec<usize>, map: &mut OrdMap<String, Vector<usize>>) {
            map.insert(el.id.clone(), path.iter().copied().collect());
            if let Some(children) = el.geometry.children() {
                for (i, child) in children.iter().enumerate() {
                    path.push(i);
                    index(child, path, map);
                    path.pop();
                }
            }
        }
        index(
            &element,
            &mut vec![self.layers.len()],
            &mut self.element_index,
        );
        self.flow_controlled.extend(flow);
        self.layers.push_back(Layer {
            cycle: None,
            birth,
            element,
        });
        Ok(())
    }

    pub fn schedule(
        &mut self,
        motions: &[Motion],
        start: Fraction,
        duration: Fraction,
        easing: Easing,
    ) -> Result<(), String> {
        self.schedule_in_window(motions, start, duration, easing, Default::default())
    }

    /// All writer validation is shared; a matching cycle permits its own successive actions.
    pub fn schedule_in_window(
        &mut self,
        motions: &[Motion],
        natural_start: Fraction,
        duration: Fraction,
        easing: Easing,
        window: crate::math::temporal::Window,
    ) -> Result<(), String> {
        if !math::finite(&duration) || duration < Fraction::zero() {
            return Err("animation duration must be nonnegative".into());
        }
        math::temporal::writer_end(natural_start, duration)?;
        let Some(interval) = window.interval(natural_start, duration)? else {
            return Ok(());
        };
        let (start, end, cycle) = (interval.start, interval.end, interval.cycle);
        // Validate a small write set before committing; do not clone the whole scene.
        let (mut additions, mut writes) = (Vec::<Element>::new(), Vec::new());
        let (mut targets, mut new_ids, mut descendants) = (
            std::collections::BTreeSet::new(),
            std::collections::BTreeSet::new(),
            std::collections::BTreeSet::new(),
        );
        let mut pending_flow = OrdSet::new();
        for motion in motions {
            collect_flow_positions(&motion.element, &self.reactive, &mut pending_flow);
            if let Some(children) = motion.element.geometry.children() {
                for child in children {
                    child.visit_ids(&mut |id| {
                        descendants.insert(id);
                    });
                }
            }
        }
        // Insert only ancestor roots, regardless of argument order. Child writers
        // then resolve against the same pending tree as their parent writers.
        for motion in motions {
            if descendants.contains(motion.element.id.as_str())
                || self.find(&motion.element.id).is_some()
                || additions.iter().any(|e| e.id == motion.element.id)
            {
                continue;
            }
            let mut duplicate = None;
            motion.element.visit_ids(&mut |id| {
                if duplicate.is_none() && (self.find(id).is_some() || !new_ids.insert(id)) {
                    duplicate = Some(id.to_owned());
                }
            });
            if let Some(id) = duplicate {
                return Err(format!("duplicate element identity '{id}'"));
            }
            additions.push(motion.element.clone());
        }
        self.check_flow_positions(&pending_flow)?;
        for motion in motions {
            if self
                .reactive
                .binding(&motion.element.id, motion.property)
                .is_some()
            {
                return Err(format!(
                    "{}.{:?} is controlled by a retained signal; animate its mutable input instead",
                    motion.element.id, motion.property
                ));
            }
            let flow_controlled = self.flow_controlled.contains(&motion.element.id)
                || pending_flow.contains(&motion.element.id);
            if motion.property == Property::Position && flow_controlled {
                return Err(flow_position_error(&motion.element.id, &self.reactive));
            }
            let centered_growth = motion.property == Property::Scale
                && (motion.to.number()?.value.is_zero()
                    || motion.from.as_ref().is_some_and(is_zero_value));
            if centered_growth && flow_controlled {
                return Err(format!(
                    "flow layout controls the size of '{}'; grow or shrink the containing Box instead",
                    motion.element.id
                ));
            }
            match self
                .find(&motion.element.id)
                .or_else(|| additions.iter().find_map(|v| v.find(&motion.element.id)))
            {
                Some(existing) if existing != &motion.element => {
                    return Err(format!(
                        "element id '{}' is used by different element definitions",
                        motion.element.id
                    ));
                }
                None => {
                    return Err(format!(
                        "duplicate or cyclic element identity '{}' in pending visual roots",
                        motion.element.id
                    ));
                }
                Some(_) => {}
            }
            if self
                .property_tracks(&motion.element.id, motion.property)
                .is_some_and(|tracks| timeline_diff::has_cycle_conflict(tracks, start, cycle))
            {
                return Err(format!(
                    "{}.{:?} has a repeating animation that owns this property until its cropped end; end or crop the repeat first, or use a separate element",
                    motion.element.id, motion.property
                ));
            }
            if !targets.insert((motion.element.id.as_str(), motion.property)) {
                return Err(format!(
                    "overlapping writers for {}.{:?}",
                    motion.element.id, motion.property
                ));
            }
            if motion.property == Property::Reveal {
                let related = |other: &Element| {
                    other.id != motion.element.id
                        && (motion.element.find(&other.id).is_some()
                            || other.find(&motion.element.id).is_some())
                };
                let pending = motions
                    .iter()
                    .any(|o| o.property == Property::Reveal && related(&o.element));
                let existing = writer_overlap(
                    self.tracks
                        .iter()
                        .filter(|(id, _)| self.find(id).is_some_and(related))
                        .filter_map(|(_, p)| p.get(&Property::Reveal))
                        .flatten(),
                    interval,
                )?;
                if pending || existing {
                    return Err(format!(
                        "overlapping ancestor/descendant reveals for '{}'; reveal the containing group, or animate parent and child in separate plays",
                        motion.element.id
                    ));
                }
                for v in std::iter::once(&motion.to).chain(motion.from.iter()) {
                    checked_number(
                        v,
                        crate::Unit::Number,
                        Some(0.into()),
                        Some(1.into()),
                        "reveal endpoints must be finite Numbers in [0,1]",
                    )?;
                }
            }
            if motion.property == Property::StretchX {
                for v in std::iter::once(&motion.to).chain(motion.from.iter()) {
                    checked_number(
                        v,
                        crate::Unit::Number,
                        Some(0.into()),
                        None,
                        "horizontal scale endpoints must be finite nonnegative Numbers",
                    )?;
                }
                if let Some(h) = motion.horizontal
                    && (!matches!(h.origin.unit, crate::Unit::Length | crate::Unit::Percent)
                        || !math::finite(&h.origin.value)
                        || !math::finite(&h.offset))
                {
                    return Err("horizontal stretch origin requires a finite pt or % value and finite pt offset".into());
                }
            }
            let element = self.find(&motion.element.id).unwrap_or(&motion.element);
            let current = self.sample_property(element, motion.property, natural_start)?;
            self.validate_centered_growth_rotation(
                motion,
                element,
                motions,
                centered_growth,
                interval,
            )?;
            let (mut from, mut to, curve) = match &motion.to {
                Value::Curve(c) if motion.property == Property::Position => {
                    (c.at(0.into())?, c.at(1.into())?, Some(c.clone()))
                }
                to => (motion.from.clone().unwrap_or(current), to.clone(), None),
            };
            if motion.property == Property::Fill {
                let (from_paint, to_paint) = (
                    crate::Paint::from_value(&from)?,
                    crate::Paint::from_value(&to)?,
                );
                if start < end {
                    math::paint::validate_paint_lerp(&from_paint, &to_paint)?;
                }
            }
            if matches!(motion.property, Property::Position | Property::Scroll) {
                let (mut a, mut b) = (from.vec2()?, to.vec2()?);
                if !matches!(b.unit, crate::Unit::Length | crate::Unit::Percent) {
                    return Err("position motion requires a List of two pt or % components".into());
                }
                if a.unit != b.unit {
                    if a.values.iter().all(|v| *v == 0.) {
                        a.unit = b.unit;
                    } else if b.values.iter().all(|v| *v == 0.) {
                        b.unit = a.unit;
                    } else {
                        return Err(
                            "position track endpoints must use matching pt or % units".into()
                        );
                    }
                    from = Value::from_vector(a.values.to_vec(), a.unit)?;
                    to = Value::from_vector(b.values.to_vec(), b.unit)?;
                }
            }
            let tracks = self.property_tracks(&motion.element.id, motion.property);
            if tracks
                .and_then(|v| v.back())
                .is_some_and(|last| last.start > start)
            {
                return Err("compiled property writers must be chronological; compose them inside Animation to order them".into());
            }
            if writer_overlap(
                tracks
                    .and_then(|v| v.back())
                    .filter(|l| l.end != l.start || l.start != start),
                interval,
            )? {
                return Err(format!(
                    "overlapping writers for {}.{:?}",
                    motion.element.id, motion.property
                ));
            }
            let easing = motion.easing.unwrap_or(easing);
            if easing == Easing::Overshoot
                && !matches!(
                    motion.property,
                    Property::Position | Property::Scroll | Property::Opacity | Property::Ripple
                )
            {
                return Err("overshoot easing supports position and opacity motions; use smootherstep for bounded scale, reveal, rotation or color motions".into());
            }
            let mut track = Track {
                curve,
                morph: (motion.property == Property::Morph)
                    .then(|| math::morph::Morph::new(from.element()?, to.element()?).map(Arc::new))
                    .transpose()?,
                interpolation: interval.interpolation,
                cycle,
                start,
                end,
                from,
                to,
                easing,
                bounded: motion.property.is_bounded(),
                reveal: motion.reveal,
                horizontal: motion.horizontal,
            };
            if track.curve.is_some() && track.interpolation.is_some() {
                track.from = track.sample_visual(motion.property, start)?;
                track.to = track.sample_visual(motion.property, end)?;
            }
            writes.push((motion.element.id.clone(), motion.property, track));
        }
        for element in additions {
            self.add(element, start)?;
        }
        for (id, property, track) in writes {
            self.tracks
                .entry(id)
                .or_default()
                .entry(property)
                .or_default()
                .push_back(track);
        }
        self.duration = self.duration.max(end);
        Ok(())
    }

    fn validate_centered_growth_rotation(
        &self,
        motion: &Motion,
        element: &Element,
        motions: &[Motion],
        centered_growth: bool,
        interval: math::temporal::Interval,
    ) -> Result<(), String> {
        if motion.property == Property::Rotation && !motion.to.number()?.value.is_zero() {
            let scale_tracks = self.property_tracks(&motion.element.id, Property::Scale);
            if scale_tracks.is_some_and(|tracks| {
                tracks.iter().any(|t| {
                    t.cycle
                        .is_some_and(|c| c.until().is_none_or(|e| e > interval.start))
                        && (is_zero_value(&t.from) || is_zero_value(&t.to))
                })
            }) {
                return Err("rotation must remain zero until the repeating centered growth ends; crop the repeat first or use scale_to without a zero endpoint".into());
            }
            if writer_overlap(
                scale_tracks
                    .into_iter()
                    .flatten()
                    .filter(|t| is_zero_value(&t.from) || is_zero_value(&t.to)),
                interval,
            )? {
                return Err("GrowFromCenter/ShrinkToCenter require zero rotation throughout the motion; sequence rotation outside the centered growth interval".into());
            }
        }
        if centered_growth
            && (!self
                .sample_property(element, Property::Rotation, interval.start)?
                .number()?
                .value
                .is_zero()
                || motions
                    .iter()
                    .any(|o| o.element.id == motion.element.id && o.property == Property::Rotation)
                || writer_overlap(
                    self.property_tracks(&motion.element.id, Property::Rotation)
                        .into_iter()
                        .flatten(),
                    interval,
                )?)
        {
            return Err("GrowFromCenter/ShrinkToCenter require zero rotation throughout the motion; use ScaleTo for rotated geometry, or reset rotation in an earlier animation call".into());
        }
        Ok(())
    }

    pub fn frame_time(&self, index: u64) -> Result<Fraction, String> {
        use num_traits::CheckedDiv;
        Fraction::from(index)
            .checked_div(&self.rate)
            .ok_or("frame time overflow".into())
    }
}

pub(crate) fn flow_controls_position(
    element: &Element,
    reactive: &crate::reactive::ReactiveGraph,
) -> bool {
    element.layout.position_mode != PositionMode::Absolute
        || reactive
            .binding(&element.id, Property::PositionMode)
            .and_then(|node| reactive.node_type(node))
            .is_some_and(|ty| !crate::Type::StringLiteral("absolute".into()).accepts(ty))
}

pub(crate) fn collect_flow_positions(
    element: &Element,
    reactive: &crate::reactive::ReactiveGraph,
    ids: &mut OrdSet<String>,
) {
    if let Some(children) = element.geometry.children() {
        if matches!(
            element.layout.placement.as_deref(),
            Some(math::view::Placement::Attach { .. })
        ) && let Some(child) = children.get(1)
        {
            ids.insert(child.id.clone());
        } else if element.layout.direction.is_some() {
            ids.extend(
                children
                    .iter()
                    .filter(|c| flow_controls_position(c, reactive))
                    .map(|c| c.id.clone()),
            );
        }
        for child in children {
            collect_flow_positions(child, reactive, ids);
        }
    }
}

fn writer_overlap<'a>(
    tracks: impl IntoIterator<Item = &'a Track>,
    interval: math::temporal::Interval,
) -> Result<bool, String> {
    for t in tracks {
        if (math::temporal::Interval {
            start: t.start,
            end: t.end,
            cycle: t.cycle,
            interpolation: t.interpolation,
        })
        .overlaps(interval)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Track {
    /// One conservative comparison serves reactive cell writers and element tracks.
    pub fn changed_from(&self, next: &Self) -> Option<Fraction> {
        if self == next {
            return None;
        }
        let fallback = self.start.min(next.start);
        if (
            self.start,
            self.end,
            self.interpolation,
            self.cycle,
            self.easing,
            self.bounded,
            self.reveal,
            self.horizontal,
        ) == (
            next.start,
            next.end,
            next.interpolation,
            next.cycle,
            next.easing,
            next.bounded,
            next.reveal,
            next.horizontal,
        ) && let Some((a, b)) = self.curve.as_ref().zip(next.curve.as_ref())
        {
            let progress = a.changed_progress(b)?;
            let (start, end) = self.interpolation.unwrap_or((self.start, self.end));
            let time = math::lerp(start, end, progress)
                .unwrap_or(fallback)
                .max(self.start);
            return (time <= self.end).then_some(self.cycle.map_or(time, |c| c.start()));
        }
        Some(fallback)
    }

    pub fn is_changing(&self) -> bool {
        self.from != self.to || self.curve.as_ref().is_some_and(|c| !c.is_constant())
    }

    pub fn at(tracks: &Vector<Self>, time: Fraction) -> Result<Option<&Self>, String> {
        timeline_diff::at(tracks, time)
    }

    pub fn progress(&self, time: Fraction) -> Result<Fraction, String> {
        ika::animation::Timing {
            start: self.start,
            end: self.end,
            interpolation: self.interpolation,
            cycle: self.cycle,
        }
        .progress(time)
    }

    pub fn sample(&self, time: Fraction) -> Result<Value, String> {
        let lerp = if matches!(&self.from, Value::Number(v) if v.unit == crate::Unit::Number) {
            math::signal_lerp
        } else {
            math::lerp
        };
        self.sample_with(time, lerp)
    }

    fn sample_visual(&self, property: Property, time: Fraction) -> Result<Value, String> {
        if property == Property::Ripple {
            return crate::ripple::sample(self, time);
        }
        self.sample_with(time, math::visual_lerp)
    }

    fn sample_with(
        &self,
        time: Fraction,
        lerp: fn(Fraction, Fraction, Fraction) -> Result<Fraction, String>,
    ) -> Result<Value, String> {
        let p = self.progress(time)?;
        if let Some(curve) = &self.curve {
            let p = if curve.duration().is_some() {
                p
            } else {
                math::eased_progress(self.easing, p)?.1
            };
            return curve.at(p);
        }
        if p >= 1.into() {
            return Ok(self.to.clone());
        }
        let p = self.easing.apply(p)?;
        let bounded_p = p.max(0.into()).min(1.into());
        if let Some(morph) = &self.morph {
            if bounded_p == 0.into() {
                return Ok(self.from.clone());
            }
            if bounded_p == 1.into() {
                return Ok(self.to.clone());
            }
            return morph.sample(self.from.element()?, bounded_p);
        }
        let scalar_p = if self.bounded || self.easing == Easing::Overshoot {
            bounded_p
        } else {
            p
        };
        let num_lerp = if matches!(
            self.easing,
            Easing::Overshoot | Easing::Spring | Easing::SpringBouncy | Easing::Interpolation(_)
        ) {
            math::visual_lerp
        } else {
            lerp
        };
        lerp_value(&self.from, &self.to, p, scalar_p, bounded_p, num_lerp)
    }
}

fn lerp_value(
    from: &Value,
    to: &Value,
    p: Fraction,
    scalar_p: Fraction,
    bounded_p: Fraction,
    num_lerp: fn(Fraction, Fraction, Fraction) -> Result<Fraction, String>,
) -> Result<Value, String> {
    match (from, to) {
        (Value::Element(a), Value::Element(b))
            if a.layout.latex.is_some() && b.layout.latex.is_some() =>
        {
            math::latex::transition(a, b, bounded_p).map(Value::Element)
        }
        (Value::Number(a), Value::Number(b)) if a.unit == b.unit => {
            Ok(Value::num(num_lerp(a.value, b.value, scalar_p)?, a.unit))
        }
        (Value::Fraction(a), Value::Fraction(b)) => {
            Ok(Value::Fraction(num_lerp(*a, *b, scalar_p)?))
        }
        (Value::List(a), Value::List(b))
            if a.len() == b.len()
                && math::operations::scalar_unit(&a.element_type).is_some()
                && math::operations::scalar_unit(&a.element_type)
                    == math::operations::scalar_unit(&b.element_type) =>
        {
            let fraction = *a.element_type == crate::Type::Fraction
                && *b.element_type == crate::Type::Fraction;
            let inner = if fraction {
                crate::Type::Fraction
            } else {
                crate::Type::Numeric(
                    math::operations::scalar_unit(&a.element_type).expect("checked numeric List"),
                )
            };
            a.try_map_values(inner, |i, f| {
                let (fn_, tn) = (f.number()?, b[i].number()?);
                let v = num_lerp(fn_.value, tn.value, p)?;
                Ok(if fraction {
                    Value::Fraction(v)
                } else {
                    Value::num(v, fn_.unit)
                })
            })
            .map(Value::List)
        }
        // Variable-length data channels commit atomically at their endpoint;
        // equal-length numeric lists were interpolated by the branch above.
        (Value::List(a), Value::List(b))
            if a.element_type.accepts(&b.element_type)
                || b.element_type.accepts(&a.element_type) =>
        {
            Ok(from.clone())
        }
        (Value::Color(a), Value::Color(b)) => {
            Ok(Value::Color(math::paint::color_lerp(a, b, bounded_p)?))
        }
        (Value::Color(_), Value::Record(_))
        | (Value::Record(_), Value::Color(_))
        | (Value::Record(_), Value::Record(_)) => {
            if let (Ok(from_paint), Ok(to_paint)) =
                (crate::Paint::from_value(from), crate::Paint::from_value(to))
            {
                Ok(math::paint::paint_lerp(&from_paint, &to_paint, bounded_p)?.value())
            } else if from.ty().accepts(&to.ty()) || to.ty().accepts(&from.ty()) {
                Ok(from.clone())
            } else {
                Err("incompatible track endpoints".into())
            }
        }
        (a, b) if a.ty().accepts(&b.ty()) || b.ty().accepts(&a.ty()) => Ok(from.clone()),
        _ => Err("incompatible track endpoints".into()),
    }
}
